//! 3D Orbit camera plot controller helpers.

use crate::app::DimConfig;
use crate::app::state::NavigationState;
use crate::data::VariableInfo;
use crate::data::multiscale::{DimDemand, ResolutionDemand};
use crate::plots::PlotType;
use crate::plots::camera::{
    DEFAULT_DISTANCE, MAX_DISTANCE, OrbitCamera, PITCH_LIMIT, TARGET_LIMIT,
};

/// WebGPU's default `max_texture_dimension_3d`: volume textures larger than
/// it may not be created (`plots/volume/textures.rs`).
const MAX_TEXTURE_3D: u32 = 2048;
/// Radians turned per screen point dragged, at the default view.
const TURN_SPEED: f32 = 0.008;
/// The sphere's default height above its unit globe, where dragging turns
/// it at `TURN_SPEED`.
const SPHERE_HEIGHT: f32 = DEFAULT_DISTANCE - 1.0;

fn camera(plot_type: PlotType, nav: &NavigationState, rect: egui::Rect) -> OrbitCamera {
    let aspect = rect.width() / rect.height().max(1.0);
    nav.orbit_camera(plot_type, aspect)
}

fn distance(plot_type: PlotType, nav: &NavigationState) -> f32 {
    let min = crate::plots::camera::min_distance(plot_type);
    nav.sphere_zoom.clamp(min, MAX_DISTANCE)
}

/// Radians turned per screen point: slower as the sphere's camera comes
/// closer to the globe, so what is under the pointer keeps up with it.
fn turn_speed(plot_type: PlotType, nav: &NavigationState) -> f32 {
    if plot_type == PlotType::Sphere {
        TURN_SPEED * ((distance(plot_type, nav) - 1.0) / SPHERE_HEIGHT).min(1.0)
    } else {
        TURN_SPEED
    }
}

/// The finest level whose window fits one GPU storage buffer. A volume
/// draws every voxel, so its x, y and z only stay within the 3D texture
/// size every WebGPU device offers; surfaces, spheres and point clouds
/// thin x and y to the canvas (`mesh_budget`), so they read no more
/// cells there than canvas pixels, as the heatmap does.
pub(super) fn resolution_demand(
    plot_type: PlotType,
    var: &VariableInfo,
    dim_config: &[DimConfig],
    canvas_px: [u32; 2],
) -> ResolutionDemand {
    if plot_type == PlotType::Volume {
        let want = DimDemand::Pixels(MAX_TEXTURE_3D);
        return super::spatial_demand(var, dim_config, want);
    }
    let mut demand = super::spatial_demand(var, dim_config, DimDemand::Any);
    super::set_canvas_xy_demand(&mut demand, var, dim_config, canvas_px);
    demand
}

pub(super) fn handle_drag(plot_type: PlotType, nav: &mut NavigationState, delta: egui::Vec2) {
    let speed = turn_speed(plot_type, nav);
    nav.sphere_rotation_y += delta.x * speed;
    nav.sphere_rotation_x =
        (nav.sphere_rotation_x + delta.y * speed).clamp(-PITCH_LIMIT, PITCH_LIMIT);
}

pub(super) fn handle_pan(
    plot_type: PlotType,
    nav: &mut NavigationState,
    delta: egui::Vec2,
    rect: egui::Rect,
) {
    if plot_type == PlotType::Sphere {
        handle_drag(plot_type, nav, delta);
        return;
    }
    let offset = camera(plot_type, nav, rect).screen_offset([delta.x, delta.y], rect.height());
    for (t, o) in nav.orbit_target.iter_mut().zip(offset) {
        *t = (*t - o).clamp(-TARGET_LIMIT, TARGET_LIMIT);
    }
}

pub(super) fn handle_zoom(
    plot_type: PlotType,
    nav: &mut NavigationState,
    factor: f32,
    anchor: egui::Pos2,
    rect: egui::Rect,
    min_zoom: f32,
) {
    if !(factor.is_finite() && factor > 0.0) {
        return;
    }
    if plot_type == PlotType::Sphere {
        // The height above the globe, divided by `factor`.
        let height = (distance(plot_type, nav) - 1.0) / factor;
        nav.sphere_zoom = (1.0 + height).clamp(min_zoom, MAX_DISTANCE);
        return;
    }
    let cam = camera(plot_type, nav, rect);
    let dist = (cam.distance / factor).clamp(min_zoom, MAX_DISTANCE);
    // The point under `anchor` at the target's depth stays under it: the
    // target moves toward it as the camera closes in.
    let from_center = anchor - rect.center();
    let under = cam.screen_offset([from_center.x, from_center.y], rect.height());
    let moved = 1.0 - dist / cam.distance;
    for (t, u) in nav.orbit_target.iter_mut().zip(under) {
        *t = (*t + u * moved).clamp(-TARGET_LIMIT, TARGET_LIMIT);
    }
    nav.sphere_zoom = dist;
}
