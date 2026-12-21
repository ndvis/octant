//! 2D and 1D planar pan/zoom plot controller helpers.

use crate::app::DimConfig;
use crate::data::VariableInfo;
use crate::data::multiscale::ResolutionDemand;
use crate::utils::apply_zoom_pan_at_point;

/// No more cells than canvas pixels along x and y (each cell at least a
/// pixel when the whole window shows), within one GPU buffer; other
/// dimensions as `base_demand`.
pub(super) fn heatmap_demand(
    var: &VariableInfo,
    dim_config: &[DimConfig],
    canvas_px: [u32; 2],
) -> ResolutionDemand {
    let mut demand = super::base_demand(var, dim_config);
    if super::set_canvas_xy_demand(&mut demand, var, dim_config, canvas_px) {
        demand.max_elements = Some(crate::plots::limits::max_storage_elements() as u64);
    }
    demand
}

pub(super) fn zoom_planar(
    zoom: &mut f32,
    pan: &mut egui::Vec2,
    factor: f32,
    anchor: egui::Pos2,
    rect: egui::Rect,
    min_zoom: f32,
    max_zoom: f32,
) {
    (*zoom, *pan) = apply_zoom_pan_at_point(
        *zoom,
        *pan,
        anchor,
        rect.center(),
        factor,
        min_zoom,
        max_zoom,
    );
}
