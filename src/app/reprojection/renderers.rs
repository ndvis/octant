//! The base layer's renderers built through its reprojection, when it has one:
//! heatmap, sphere and 3D coastlines (also used by `pipeline/rebuild_2d.rs`),
//! and overlays on the base layer's grid drawn through the base's reprojection.

use std::sync::Arc;

use eframe::egui_wgpu::RenderState;

use super::Reprojection;
use crate::app::layers::Layer;
use crate::data::MatrixData;
use crate::plots::{
    Coastline3DRenderer, CoastlineLod, HeatmapRenderer, SphereRenderer, SurfaceRenderer,
};

/// A sphere renderer of `mesh`, its cells placed through `reprojection` when given.
pub(crate) fn sphere_for(
    rs: &RenderState,
    mesh: &MatrixData,
    reprojection: Option<&Reprojection>,
) -> SphereRenderer {
    let (device, format) = (&rs.device, rs.target_format);
    let (values, w, h) = (&mesh.values, mesh.width, mesh.height);
    match reprojection {
        Some(r) => {
            let table = [r.globe.lon.as_slice(), r.globe.lat.as_slice()];
            SphereRenderer::new_sphere_reprojected(device, format, values, [w, h], table)
        }
        None => {
            let (cx, cy) = (mesh.grid.coords_x(), mesh.grid.coords_y());
            SphereRenderer::new_sphere_with_coords(device, format, values, w, h, cx, cy)
        }
    }
}

/// A surface renderer of `mesh`, placed in `reprojection`'s display when given.
pub(crate) fn surface_for(
    rs: &RenderState,
    mesh: &MatrixData,
    reprojection: Option<&Reprojection>,
) -> SurfaceRenderer {
    let (device, format) = (&rs.device, rs.target_format);
    let (values, w, h) = (&mesh.values, mesh.width, mesh.height);
    match reprojection {
        Some(r) => {
            let t = r.surface_table();
            let table = [t.lon.as_slice(), t.lat.as_slice()];
            let display = r.surface_display();
            SurfaceRenderer::new_surface_reprojected(device, format, values, [w, h], table, display)
        }
        None => {
            let (cx, cy) = (mesh.grid.coords_x(), mesh.grid.coords_y());
            SurfaceRenderer::new_surface_with_coords(device, format, values, w, h, cx, cy)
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
    match reprojection {
        Some(r) => {
            let table = r.table.as_heatmap();
            let coast =
                Coastline3DRenderer::new_reprojected(device, format, verts, values, [w, h], &table);
            if let Some(line) = r.surface_coastlines(verts) {
                coast.swap_line_list(device, &rs.queue, &line);
            }
            coast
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

/// Builds `layer`'s heatmap, sphere and surface again, through its
/// reprojection if it has one; its detail renderers go (the next tile makes
/// them over the new table).
pub(super) fn rebuild_heatmaps(layer: &mut Layer, rs: &RenderState) {
    let (data, renderers) = (&layer.data, &mut layer.renderers);
    let Some(matrix) = data.matrix.as_ref() else {
        return;
    };
    let reprojection = data.reprojection.ready.as_deref();
    renderers.heatmap = Some(Arc::new(heatmap_for(rs, matrix, reprojection)));
    let mesh = data.mesh.as_ref().map_or(matrix, |g| &g.matrix);
    if renderers.sphere.is_some() {
        renderers.sphere = Some(Arc::new(sphere_for(rs, mesh, reprojection)));
    }
    if renderers.surface.is_some() {
        renderers.surface = Some(Arc::new(surface_for(rs, mesh, reprojection)));
    }
    renderers.detail = None;
    renderers.detail_sphere = None;
}

/// Turns `layer`'s heatmaps (whole and detail) and surface to another display
/// centre, nothing else of theirs changed.
pub(super) fn turn_heatmaps(layer: &Layer, centre: [f32; 2]) {
    let renderers = &layer.renderers;
    if let Some(surface) = renderers.surface.as_ref().filter(|s| s.reprojected) {
        surface.set_display_centre(centre);
    }
    for heatmap in [&renderers.heatmap, &renderers.detail]
        .into_iter()
        .flatten()
    {
        heatmap.set_display_centre(centre);
    }
}

impl crate::app::OctantApp {
    /// Gives each overlay drawn cell for cell over the base layer (the same
    /// grid, CRS and window) the base's reprojection, so it sits on the base in
    /// every display; others draw without one. Rebuilds an overlay's heatmaps
    /// when that changes, or only turns them when the orthographic globe turned.
    pub(crate) fn sync_overlay_reprojections(&mut self) {
        let Some(rs) = self.wgpu_render_state.as_ref() else {
            return;
        };
        let (base, overlays) = self.layers.base_and_overlays_mut();
        let shared = base.data.reprojection.ready.as_ref();
        for overlay in overlays {
            let wanted = shared.filter(|_| overlay.alignment.is_drawn());
            let change = change(overlay.data.reprojection.ready.as_ref(), wanted);
            if change == Change::Same {
                continue;
            }
            overlay.data.reprojection.ready = wanted.cloned();
            overlay.data.reprojection.view = None;
            match change {
                Change::Turn(centre) => turn_heatmaps(overlay, centre),
                Change::Same | Change::Rebuild => rebuild_heatmaps(overlay, rs),
            }
        }
    }
}

/// What a layer's heatmaps need when its reprojection goes from `held` to `wanted`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Change {
    Same,
    /// Only the display's centre moved (the orthographic globe turned).
    Turn([f32; 2]),
    Rebuild,
}

pub(super) fn change(
    held: Option<&Arc<Reprojection>>,
    wanted: Option<&Arc<Reprojection>>,
) -> Change {
    match (held, wanted) {
        (None, None) => Change::Same,
        (Some(a), Some(b)) if Arc::ptr_eq(a, b) => Change::Same,
        (Some(a), Some(b)) => a.turned_to(b).map_or(Change::Rebuild, Change::Turn),
        _ => Change::Rebuild,
    }
}
