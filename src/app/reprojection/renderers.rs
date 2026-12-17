//! The base layer's renderers built through its reprojection, when it has one:
//! heatmap, sphere and 3D coastlines (also used by `pipeline/rebuild_2d.rs`).

use eframe::egui_wgpu::RenderState;

use super::Reprojection;
use crate::data::MatrixData;
use crate::plots::{Coastline3DRenderer, CoastlineLod, HeatmapRenderer, SphereRenderer};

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
