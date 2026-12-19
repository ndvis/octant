//! The base layer's renderers built through its reprojection, when it has one:
//! heatmap, sphere and 3D coastlines (also used by `pipeline/rebuild_2d.rs`),
//! and overlays on the base layer's grid drawn through the base's reprojection.

use std::sync::Arc;

use eframe::egui_wgpu::RenderState;

use super::Reprojection;
use crate::app::layers::{Layer, LayerData};
use crate::data::MatrixData;
use crate::plots::{Coastline3DRenderer, CoastlineLod, HeatmapRenderer, SphereRenderer};

/// Whether a layer with `data` can draw through a reprojection: not with a
/// pyramid, whose heatmap draws its own levels (its sphere stays off the table too).
pub(crate) fn reprojectable(data: &LayerData) -> bool {
    data.pyramid.is_none()
}

/// The reprojection a layer with `data` draws through, if it has one it can use.
pub(crate) fn drawn_reprojection(data: &LayerData) -> Option<&Reprojection> {
    (data.reprojection.ready.as_deref()).filter(|_| reprojectable(data))
}

/// Lets `overlays` drop the base meshes they drape on, now replaced.
pub(crate) fn release_draped_heights(overlays: &[Layer]) {
    let meshes = overlays
        .iter()
        .flat_map(|l| [&l.renderers.sphere, &l.renderers.surface]);
    for mesh in meshes.flatten() {
        mesh.heights.release();
    }
}

/// A sphere renderer of `mesh`, its cells placed through `reprojection` when given.
pub(crate) fn sphere_for(
    rs: &RenderState,
    mesh: &MatrixData,
    reprojection: Option<&Reprojection>,
) -> SphereRenderer {
    let (device, format) = (&rs.device, rs.target_format);
    let (values, w, h) = (&mesh.values, mesh.width, mesh.height);
    match reprojection.and_then(|r| r.globe.as_ref()) {
        Some(globe) => {
            let table = [globe.lon.as_slice(), globe.lat.as_slice()];
            SphereRenderer::new_sphere_reprojected(device, format, values, [w, h], table)
        }
        None => {
            let (cx, cy) = (mesh.grid.coords_x(), mesh.grid.coords_y());
            SphereRenderer::new_sphere_with_coords(device, format, values, w, h, cx, cy)
        }
    }
}

/// 3D coastlines at `lod` with heights from `mesh`, read through
/// `reprojection`'s table when given.
pub(crate) fn coastline_for(
    rs: &RenderState,
    lod: CoastlineLod,
    mesh: &MatrixData,
    reprojection: Option<&Reprojection>,
) -> Coastline3DRenderer {
    let (device, format) = (&rs.device, rs.target_format);
    let buf = crate::plots::load_coastline_sync(lod);
    let (verts, values, w, h) = (buf.as_slice(), &mesh.values, mesh.width, mesh.height);
    // Through the heatmap's table only over a sphere placed through it.
    match reprojection.filter(|r| r.globe.is_some()) {
        Some(r) => {
            let table = r.table.as_heatmap();
            Coastline3DRenderer::new_reprojected(device, format, verts, values, [w, h], &table)
        }
        None => {
            let (cx, cy) = (mesh.grid.coords_x(), mesh.grid.coords_y());
            Coastline3DRenderer::new(device, format, verts, values, w, h, cx, cy)
        }
    }
}

/// A heatmap renderer of `matrix`, drawn through `reprojection` when given.
pub(crate) fn heatmap_for(
    rs: &RenderState,
    matrix: &MatrixData,
    reprojection: Option<&Reprojection>,
) -> HeatmapRenderer {
    let (device, format) = (&rs.device, rs.target_format);
    let (values, w, h) = (&matrix.values, matrix.width, matrix.height);
    match reprojection {
        Some(r) => {
            HeatmapRenderer::new_reprojected(device, format, values, [w, h], &r.table.as_heatmap())
        }
        None => {
            let (cx, cy) = (matrix.grid.coords_x(), matrix.grid.coords_y());
            HeatmapRenderer::new_with_coords(device, format, values, w, h, cx, cy)
        }
    }
}

/// Builds `layer`'s heatmap and sphere again, through its reprojection if it
/// has one; its detail renderers and tile go, decided again over the new table.
pub(super) fn rebuild_heatmaps(layer: &mut Layer, rs: &RenderState) {
    // Its table changed: the tile is decided again, over the new one.
    layer.renderers.detail = None;
    layer.renderers.detail_sphere = None;
    layer.data.detail.discard_tile();
    let (data, renderers) = (&layer.data, &mut layer.renderers);
    let Some(matrix) = data.matrix.as_ref() else {
        return;
    };
    let reprojection = drawn_reprojection(data);
    // A pyramid's heatmap is the pipeline's to build (`rebuild_2d.rs`).
    if reprojectable(data) {
        renderers.heatmap = Some(Arc::new(heatmap_for(rs, matrix, reprojection)));
    }
    if renderers.sphere.is_some() {
        let mesh = data.mesh.as_ref().map_or(matrix, |g| &g.matrix);
        renderers.sphere = Some(Arc::new(sphere_for(rs, mesh, reprojection)));
    }
}

/// Puts `layer`'s heatmap in the display its reprojection `with_display` moved
/// to: data and lon/lat table stay on the GPU, only how the quad reads them
/// changes. `false` when it has no reprojected heatmap to keep (rebuild it).
pub(super) fn switch_display(layer: &mut Layer, rs: &RenderState) -> bool {
    let ready = layer.data.reprojection.ready.as_deref();
    let heatmap = layer
        .renderers
        .heatmap
        .as_ref()
        .filter(|h| h.is_reprojected());
    let (Some(r), Some(h)) = (ready, heatmap) else {
        return false;
    };
    // Back to the plot's table from a zoomed view's, then its new display.
    super::view::global(h, r, &rs.queue);
    h.set_display(r.table.display);
    // Tiles' tables are composed with the old display; a turned globe's pan
    // is back to zero, so its view must be decided again to load tiles.
    layer.renderers.detail = None;
    layer.data.detail.discard_tile();
    true
}

impl crate::app::OctantApp {
    /// Gives each overlay drawn cell for cell over the base layer (the same
    /// grid and window; its CRS taken to be the base's) the base's
    /// reprojection, so it sits on the base in every display; others draw
    /// without one. Rebuilds an overlay's heatmaps when that changes, or only
    /// switches their display when the table is kept.
    pub(super) fn sync_overlay_reprojections(&mut self) {
        let Some(rs) = self.wgpu_render_state.as_ref() else {
            return;
        };
        let (base, overlays) = self.layers.base_and_overlays_mut();
        let shared = base.data.reprojection.ready.as_ref();
        for overlay in overlays {
            let drawn = reprojectable(&overlay.data) && overlay.alignment.is_drawn();
            let wanted = shared.filter(|_| drawn);
            let change = change(overlay.data.reprojection.ready.as_ref(), wanted);
            if change == Change::Same {
                continue;
            }
            overlay.data.reprojection.ready = wanted.cloned();
            if change == Change::Rebuild || !switch_display(overlay, rs) {
                rebuild_heatmaps(overlay, rs);
            }
        }
    }
}

/// What a layer's heatmaps need when its reprojection goes from `held` to `wanted`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Change {
    Same,
    /// Another GPU display over the same lon/lat table (`with_display`): a
    /// preset switch or the orthographic globe turned.
    Switch,
    Rebuild,
}

/// The [`Change`] from `held` to `wanted`.
pub(super) fn change(
    held: Option<&Arc<Reprojection>>,
    wanted: Option<&Arc<Reprojection>>,
) -> Change {
    match (held, wanted) {
        (None, None) => Change::Same,
        (Some(a), Some(b)) if Arc::ptr_eq(a, b) => Change::Same,
        (Some(a), Some(b)) if Arc::ptr_eq(&a.table.u, &b.table.u) => Change::Switch,
        _ => Change::Rebuild,
    }
}
