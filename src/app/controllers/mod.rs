//! Plot controllers managing plot-specific camera interaction, zoom/pan navigation, and resolution demand.

mod orbit;
mod planar;
#[cfg(test)]
mod tests;

use crate::app::DimConfig;
use crate::app::state::NavigationState;
use crate::data::VariableInfo;
use crate::data::multiscale::{DimDemand, ResolutionDemand};
use crate::plots::PlotType;

/// Plot-type controller for navigation, camera interactions, and resolution demand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotController {
    Heatmap,
    Line,
    Orbit(PlotType),
}

/// Returns the controller for the specified plot type.
pub const fn controller_for(plot_type: PlotType) -> PlotController {
    match plot_type {
        PlotType::Heatmap => PlotController::Heatmap,
        PlotType::Line => PlotController::Line,
        PlotType::Volume
        | PlotType::Surface
        | PlotType::Sphere
        | PlotType::PointCloud
        | PlotType::Points => PlotController::Orbit(plot_type),
    }
}

impl PlotController {
    /// Resets pan, zoom, or camera angle to initial defaults.
    pub fn reset_view(self, nav: &mut NavigationState) {
        match self {
            Self::Heatmap => nav.reset_heatmap(),
            Self::Line => nav.reset_line(),
            Self::Orbit(_) => nav.reset_3d_camera(),
        }
    }

    /// Handles a one-finger or primary button drag of `delta` screen points
    /// (orbiting in 3D, panning in 2D/1D).
    pub fn handle_drag(self, nav: &mut NavigationState, delta: egui::Vec2) {
        match self {
            Self::Heatmap => nav.heatmap_pan += delta,
            Self::Line => nav.line_pan += delta,
            Self::Orbit(plot_type) => orbit::handle_drag(plot_type, nav, delta),
        }
    }

    /// Rotates a 3D globe's local heading by `radians`.
    pub fn handle_roll(self, nav: &mut NavigationState, radians: f32) {
        if let Self::Orbit(plot_type) = self {
            orbit::handle_roll(plot_type, nav, radians);
        }
    }

    /// Cursor-locked globe surface grab (`PlotType::Sphere`). Returns `true`
    /// when both pointer positions hit the unit sphere.
    pub fn handle_sphere_grab(
        self,
        nav: &mut NavigationState,
        prev_pos: egui::Pos2,
        curr_pos: egui::Pos2,
        rect: egui::Rect,
    ) -> bool {
        match self {
            Self::Orbit(PlotType::Sphere) => {
                orbit::handle_sphere_grab(nav, prev_pos, curr_pos, rect)
            }
            _ => false,
        }
    }

    /// Moves the picture `delta` screen points with the pointer on canvas
    /// `rect`: two-finger drags, and in 3D secondary button or Shift drags.
    pub fn handle_pan(self, nav: &mut NavigationState, delta: egui::Vec2, rect: egui::Rect) {
        match self {
            Self::Heatmap | Self::Line => self.handle_drag(nav, delta),
            Self::Orbit(plot_type) => orbit::handle_pan(plot_type, nav, delta, rect),
        }
    }

    /// Zooms by `factor` (above 1 magnifies) about `anchor` on canvas `rect`,
    /// keeping what is under it in place.
    pub fn handle_zoom(
        self,
        nav: &mut NavigationState,
        factor: f32,
        anchor: egui::Pos2,
        rect: egui::Rect,
    ) {
        let min = self.min_zoom();
        match self {
            Self::Heatmap => planar::zoom_planar(
                &mut nav.heatmap_zoom,
                &mut nav.heatmap_pan,
                factor,
                anchor,
                rect,
                min,
                nav.heatmap_max_zoom,
            ),
            Self::Line => planar::zoom_planar(
                &mut nav.line_zoom,
                &mut nav.line_pan,
                factor,
                anchor,
                rect,
                min,
                crate::app::state::navigation::MAX_ZOOM,
            ),
            Self::Orbit(plot_type) => orbit::handle_zoom(plot_type, nav, factor, anchor, rect, min),
        }
    }

    /// What this plot needs from a multiscale variable `var` with dimension
    /// roles `dim_config`, drawn on a canvas of `canvas_px` physical pixels
    /// (`crate::data::multiscale::fit_level` picks the level from it).
    pub fn resolution_demand(
        self,
        var: &VariableInfo,
        dim_config: &[DimConfig],
        canvas_px: [u32; 2],
    ) -> ResolutionDemand {
        match self {
            Self::Heatmap => planar::heatmap_demand(var, dim_config, canvas_px),
            Self::Line => orbit::resolution_demand(PlotType::Volume, var, dim_config, canvas_px),
            Self::Orbit(plot_type) => {
                orbit::resolution_demand(plot_type, var, dim_config, canvas_px)
            }
        }
    }

    /// Minimum zoom level allowed for this plot type (in 3D, the closest
    /// camera distance).
    pub fn min_zoom(self) -> f32 {
        match self {
            Self::Heatmap | Self::Line => 0.1,
            Self::Orbit(plot_type) => crate::plots::camera::min_distance(plot_type),
        }
    }
}

/// What a plot needs along `var`'s dimensions before its own (x, y, z):
/// animated and channel dimensions whole (playback steps and channels are
/// level-0 indices), any other at any level (a collapsed one reads the
/// coarse cell holding its index).
pub(super) fn base_demand(var: &VariableInfo, dim_config: &[DimConfig]) -> ResolutionDemand {
    let channel = var.channel_axis();
    let dims = (0..var.shape.len())
        .map(|d| {
            let animated = dim_config
                .get(d)
                .is_some_and(|c| c.animation == crate::app::AnimationRole::Animated);
            if animated || Some(d) == channel {
                DimDemand::Full
            } else {
                DimDemand::Any
            }
        })
        .collect();
    ResolutionDemand {
        dims,
        max_elements: None,
    }
}

/// `want` along `var`'s x, y and z, its other dimensions as `base_demand`,
/// within one GPU storage buffer.
pub(super) fn spatial_demand(
    var: &VariableInfo,
    dim_config: &[DimConfig],
    want: DimDemand,
) -> ResolutionDemand {
    let mut demand = base_demand(var, dim_config);
    let (x, y, z) = crate::app::DimConfig::resolve_spatial_dims(var, dim_config);
    for d in [x, y, z].into_iter().flatten() {
        if let Some(slot) = demand.dims.get_mut(d) {
            *slot = want;
        }
    }
    demand.max_elements = Some(crate::plots::common::MAX_GPU_STORAGE_BUFFER_ELEMENTS as u64);
    demand
}

/// Sets `demand`'s x and y spatial axes to `DimDemand::Pixels(canvas_px)`;
/// returns whether distinct x and y axes were found.
pub(super) fn set_canvas_xy_demand(
    demand: &mut ResolutionDemand,
    var: &VariableInfo,
    dim_config: &[DimConfig],
    canvas_px: [u32; 2],
) -> bool {
    if let (Some(x), Some(y), _) = crate::app::DimConfig::resolve_spatial_dims(var, dim_config)
        && x != y
    {
        demand.dims[x] = DimDemand::Pixels(canvas_px[0]);
        demand.dims[y] = DimDemand::Pixels(canvas_px[1]);
        return true;
    }
    false
}
