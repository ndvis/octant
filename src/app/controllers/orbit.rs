//! 3D Orbit camera plot controller helpers.

use crate::app::DimConfig;
use crate::app::state::NavigationState;
use crate::data::VariableInfo;
use crate::data::multiscale::{DimDemand, ResolutionDemand};
use crate::plots::PlotType;
use crate::plots::camera::{
    DEFAULT_DISTANCE, MAX_DISTANCE, MAX_SPHERE_TILT, OrbitCamera, PITCH_LIMIT, TARGET_LIMIT,
    intersect_unit_sphere,
};
use crate::plots::quat::Quat;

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

/// Radians turned per screen point: slower as the sphere's camera comes
/// closer to the globe, so what is under the pointer keeps up with it.
fn turn_speed(plot_type: PlotType, nav: &NavigationState) -> f32 {
    if plot_type == PlotType::Sphere {
        TURN_SPEED * ((nav.orbit_distance(plot_type) - 1.0) / SPHERE_HEIGHT).min(1.0)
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
    let (dx, dy) = if plot_type == PlotType::Sphere && nav.sphere_heading.abs() > 1e-5 {
        let (s, c) = nav.sphere_heading.sin_cos();
        (c * delta.x - s * delta.y, s * delta.x + c * delta.y)
    } else {
        (delta.x, delta.y)
    };
    nav.sphere_rotation_y += dx * speed;
    nav.sphere_rotation_x = (nav.sphere_rotation_x + dy * speed).clamp(-PITCH_LIMIT, PITCH_LIMIT);
}

/// Cursor-locked ray-sphere drag: keeps the globe surface point under the
/// pointer attached to the cursor as it moves from `prev_pos` to `curr_pos`.
/// Off the globe the same move is grabbed at the canvas center, so the turn
/// keeps its speed as the pointer crosses the limb (and inertia replays it).
pub(super) fn handle_sphere_grab(
    nav: &mut NavigationState,
    prev_pos: egui::Pos2,
    curr_pos: egui::Pos2,
    rect: egui::Rect,
) -> bool {
    let center = rect.center();
    grab_between(nav, prev_pos, curr_pos, rect)
        || grab_between(nav, center, center + (curr_pos - prev_pos), rect)
}

fn grab_between(
    nav: &mut NavigationState,
    prev_pos: egui::Pos2,
    curr_pos: egui::Pos2,
    rect: egui::Rect,
) -> bool {
    let cam = camera(PlotType::Sphere, nav, rect);
    let (o0, d0) = cam.ray_at(prev_pos, rect);
    let (o1, d1) = cam.ray_at(curr_pos, rect);
    let (Some(p0), Some(p1)) = (intersect_unit_sphere(o0, d0), intersect_unit_sphere(o1, d1))
    else {
        return false;
    };
    let q_grab = Quat::from_two_unit_vecs(p1, p0);
    let focus =
        Quat::from_turntable(nav.sphere_rotation_x, nav.sphere_rotation_y).to_mat3_rows()[2];
    let next = q_grab.rotate_vec(focus);
    nav.sphere_rotation_x = next[1]
        .clamp(-1.0, 1.0)
        .asin()
        .clamp(-PITCH_LIMIT, PITCH_LIMIT);
    nav.sphere_rotation_y = (-next[0]).atan2(next[2]);
    true
}

pub(super) fn handle_roll(plot_type: PlotType, nav: &mut NavigationState, radians: f32) {
    if plot_type == PlotType::Sphere {
        nav.turn_heading(radians);
    }
}

pub(super) fn handle_pan(
    plot_type: PlotType,
    nav: &mut NavigationState,
    delta: egui::Vec2,
    rect: egui::Rect,
) {
    if plot_type == PlotType::Sphere {
        nav.turn_heading(delta.x * TURN_SPEED);
        nav.sphere_tilt = (nav.sphere_tilt - delta.y * TURN_SPEED).clamp(0.0, MAX_SPHERE_TILT);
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
        let height = (nav.orbit_distance(plot_type) - 1.0) / factor;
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
