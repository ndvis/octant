//! Unit tests for smooth camera inertia, damped scroll zoom, and eased transitions.

use super::NavigationState;
use super::camera_motion::{CameraPreset, DragKind};
use crate::plots::PlotType;
use egui::{Rect, pos2, vec2};

const RECT: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 600.0));

#[test]
fn release_inertia_coasts_and_settles_to_rest() {
    let mut nav = NavigationState::default();
    let mut now = 1.0_f64;
    for _ in 0..4 {
        now += 1.0 / 60.0;
        nav.motion
            .record_drag(vec2(12.0, 0.0), 1.0 / 60.0, now, DragKind::Orbit);
    }
    nav.motion.end_drag(now + 1.0 / 60.0, 1.0 / 60.0);
    let before = nav.sphere_rotation_y;
    let mut frames = 0;
    while nav.step_motion(1.0 / 60.0, RECT, PlotType::Surface) {
        frames += 1;
        assert!(frames < 200, "inertia must settle");
    }
    assert!(frames > 5, "should coast smoothly for multiple frames");
    assert!(nav.sphere_rotation_y > before);
    assert!(!nav.motion.is_active());
}

#[test]
fn pause_before_release_suppresses_inertia() {
    let mut nav = NavigationState::default();
    nav.motion
        .record_drag(vec2(20.0, 0.0), 1.0 / 60.0, 1.0, DragKind::Orbit);
    nav.motion.end_drag(1.2, 1.0 / 60.0);
    assert!(!nav.step_motion(1.0 / 60.0, RECT, PlotType::Surface));
    assert!(!nav.motion.is_active());
}

#[test]
fn flick_at_slow_frame_rate_still_coasts() {
    let mut nav = NavigationState::default();
    nav.motion
        .record_drag(vec2(20.0, 0.0), 0.1, 1.0, DragKind::Orbit);
    nav.motion.end_drag(1.1, 0.1);
    assert!(nav.step_motion(0.1, RECT, PlotType::Surface));
}

#[test]
fn smooth_zoom_converges_to_requested_factor() {
    let mut nav = NavigationState::default();
    nav.motion.params.zoom_tau = 0.055;
    nav.motion.queue_zoom(2.0, RECT.center());
    let mut frames = 0;
    while nav.step_motion(1.0 / 60.0, RECT, PlotType::Heatmap) {
        frames += 1;
        assert!(frames < 200, "zoom must settle");
    }
    assert!(frames > 3);
    assert!(
        (nav.heatmap_zoom - 2.0).abs() < 1e-3,
        "got {}",
        nav.heatmap_zoom
    );
}

#[test]
fn reset_tween_eases_to_default_and_cancels_on_input() {
    let mut nav = NavigationState {
        sphere_rotation_x: 1.0,
        sphere_rotation_y: 2.0,
        sphere_zoom: 5.0,
        orbit_target: [1.0, -0.5, 0.25],
        ..Default::default()
    };
    nav.start_reset_tween(PlotType::Surface);
    assert!(nav.step_motion(0.14, RECT, PlotType::Surface));
    assert!(nav.sphere_zoom > 2.5 && nav.sphere_zoom < 5.0);

    for _ in 0..20 {
        nav.step_motion(0.02, RECT, PlotType::Surface);
    }
    assert!((nav.sphere_zoom - 2.5).abs() < 1e-4);
    assert!((nav.sphere_rotation_x - 0.25).abs() < 1e-4);
    assert_eq!(nav.orbit_target, [0.0; 3]);
    assert!(!nav.motion.is_active());
}

#[test]
fn disabling_smooth_camera_stops_inertia_and_motion() {
    let mut nav = NavigationState::default();
    nav.motion.params.enabled = false;
    nav.motion
        .record_drag(vec2(25.0, 0.0), 1.0 / 60.0, 1.0, DragKind::Orbit);
    nav.motion.end_drag(1.0 + 1.0 / 60.0, 1.0 / 60.0);
    assert!(!nav.step_motion(1.0 / 60.0, RECT, PlotType::Surface));
    assert!(!nav.motion.is_active());
}

#[test]
fn cancel_drops_saved_coast_velocity() {
    // The canvas cancels while the compass or slice gizmo holds the pointer,
    // so a flick paused under them must not spin on after release.
    let mut nav = NavigationState::default();
    nav.motion
        .record_drag(vec2(20.0, 0.0), 1.0 / 60.0, 1.0, DragKind::Orbit);
    nav.motion.end_drag(1.0 + 1.0 / 60.0, 1.0 / 60.0);
    nav.motion.cancel();
    assert!(!nav.step_motion(1.0 / 60.0, RECT, PlotType::Surface));
    assert!(!nav.motion.is_active());
}

#[test]
fn reset_tween_wraps_large_yaw() {
    let mut nav = NavigationState {
        sphere_rotation_y: 1000.0,
        ..Default::default()
    };
    nav.start_reset_tween(PlotType::Surface);
    while nav.step_motion(0.05, RECT, PlotType::Surface) {}
    let y = nav.sphere_rotation_y;
    assert!(
        y.abs() < 1e-4 || (y - std::f32::consts::TAU).abs() < 1e-4,
        "got {y}"
    );
}

#[test]
fn reset_tween_matches_reset_view() {
    let mut nav = NavigationState {
        heatmap_zoom: 3.0,
        heatmap_pan: vec2(40.0, -10.0),
        line_zoom: 2.0,
        ..Default::default()
    };
    nav.start_reset_tween(PlotType::Heatmap);
    while nav.step_motion(0.05, RECT, PlotType::Heatmap) {}
    assert_eq!((nav.heatmap_zoom, nav.heatmap_pan), (1.0, vec2(0.0, 0.0)));
    assert_eq!(nav.line_zoom, 2.0, "a heatmap reset leaves the line view");
}

#[test]
fn default_zoom_applies_in_one_frame() {
    // egui already smooths the wheel; the default adds no damping on top.
    let mut nav = NavigationState::default();
    nav.motion.queue_zoom(2.0, RECT.center());
    assert!(nav.step_motion(1.0 / 60.0, RECT, PlotType::Heatmap));
    assert!(
        (nav.heatmap_zoom - 2.0).abs() < 1e-4,
        "got {}",
        nav.heatmap_zoom
    );
    assert!(!nav.step_motion(1.0 / 60.0, RECT, PlotType::Heatmap));
}

#[test]
fn preset_tweens_reach_target_views() {
    let mut nav = NavigationState::default();
    nav.start_preset_tween(CameraPreset::Side);
    for _ in 0..30 {
        nav.step_motion(0.016, RECT, PlotType::Volume);
    }
    assert!(nav.sphere_rotation_x.abs() < 1e-3);
    assert!((nav.sphere_rotation_y - std::f32::consts::FRAC_PI_2).abs() < 1e-3);

    nav.start_preset_tween(CameraPreset::Top);
    for _ in 0..30 {
        nav.step_motion(0.016, RECT, PlotType::Volume);
    }
    assert!((nav.sphere_rotation_x - crate::plots::camera::PITCH_LIMIT).abs() < 1e-3);

    // With smooth motion off, presets snap immediately.
    nav.motion.params.enabled = false;
    nav.start_preset_tween(CameraPreset::Front);
    assert_eq!(nav.sphere_rotation_x, 0.0);
    assert_eq!(nav.sphere_rotation_y, 0.0);
}

#[test]
fn the_globe_glides_on_at_the_speed_its_grab_turned_it() {
    use crate::app::controllers::controller_for;
    let globe = controller_for(PlotType::Sphere);
    let (dt, delta) = (1.0 / 60.0, vec2(12.0, 0.0));
    let c = RECT.center();
    let mut nav = NavigationState::default();
    let mut now = 1.0_f64;
    let mut dragged = 0.0;
    for _ in 0..12 {
        now += f64::from(dt);
        let before = nav.sphere_rotation_y;
        assert!(globe.handle_sphere_grab(&mut nav, c, c + delta, RECT));
        dragged = nav.sphere_rotation_y - before;
        nav.motion.record_drag(delta, dt, now, DragKind::Orbit);
    }
    nav.motion.end_drag(now + f64::from(dt), dt);
    let before = nav.sphere_rotation_y;
    assert!(nav.step_motion(dt, RECT, PlotType::Sphere));
    let glided = nav.sphere_rotation_y - before;
    assert!(
        (glided / dragged - 1.0).abs() < 0.05,
        "glided {glided} per frame after dragging {dragged}"
    );
}
