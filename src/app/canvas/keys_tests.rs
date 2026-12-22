//! Canvas keys, headless: arrows pan as a drag of the same length would,
//! orbit 3D plots, zoom and reset; the probe and the crop box take the
//! arrows while shown; nothing moves while another widget holds focus.

use super::{canvas_id, keys::handle_canvas_keys};
use crate::app::OctantApp;
use crate::app::controllers::controller_for;
use crate::plots::PlotType;
use crate::ui::hover::probe;
use crate::ui::test_input::Harness;
use egui::{Key, Modifiers, Rect, Vec2, pos2, vec2};

const CANVAS: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 600.0));

fn run(app: &mut OctantApp, plot_type: PlotType) -> impl FnMut(&mut egui::Ui) + '_ {
    move |ui| {
        let response = ui.interact(CANVAS, canvas_id(), egui::Sense::drag());
        handle_canvas_keys(app, ui, &response, CANVAS, plot_type);
    }
}

fn press(app: &mut OctantApp, plot_type: PlotType, keys: &[(Key, Modifiers)]) {
    let mut h = Harness::new(CANVAS);
    for &(key, modifiers) in keys {
        h.key(key, modifiers, &mut run(app, plot_type));
    }
}

const NONE: Modifiers = Modifiers::NONE;

#[test]
fn arrows_pan_the_heatmap_as_a_drag_would() {
    let mut app = OctantApp::default();
    press(&mut app, PlotType::Heatmap, &[(Key::ArrowRight, NONE)]);
    let mut dragged = OctantApp::default().view.nav;
    controller_for(PlotType::Heatmap).handle_pan(&mut dragged, vec2(-40.0, 0.0), CANVAS);
    assert_eq!(app.view.nav.heatmap_pan, dragged.heatmap_pan);
    assert!(app.view.nav.heatmap_pan.x < 0.0, "the view moves right");

    let mut fast = OctantApp::default();
    press(
        &mut fast,
        PlotType::Heatmap,
        &[(Key::ArrowRight, Modifiers::SHIFT)],
    );
    assert!(
        fast.view.nav.heatmap_pan.x < app.view.nav.heatmap_pan.x * 2.0,
        "Shift pans further"
    );
}

#[test]
fn plus_and_minus_zoom_and_zero_resets() {
    let mut app = OctantApp::default();
    let start = app.view.nav.heatmap_zoom;
    press(
        &mut app,
        PlotType::Heatmap,
        &[(Key::Plus, Modifiers::SHIFT)],
    );
    assert!(app.view.nav.heatmap_zoom > start);
    press(
        &mut app,
        PlotType::Heatmap,
        &[(Key::Minus, NONE), (Key::Minus, NONE)],
    );
    assert!(app.view.nav.heatmap_zoom < start);
    press(
        &mut app,
        PlotType::Heatmap,
        &[(Key::ArrowUp, NONE), (Key::Num0, NONE)],
    );
    assert_eq!(app.view.nav.heatmap_zoom, start);
    assert_eq!(app.view.nav.heatmap_pan, Vec2::ZERO);
}

#[test]
fn arrows_orbit_3d_plots_and_shift_pans_them() {
    let start = OctantApp::default().view.nav;
    let mut app = OctantApp::default();
    press(&mut app, PlotType::Surface, &[(Key::ArrowLeft, NONE)]);
    assert_ne!(app.view.nav.sphere_rotation_y, start.sphere_rotation_y);
    assert_eq!(app.view.nav.orbit_target, start.orbit_target);

    let mut panned = OctantApp::default();
    press(
        &mut panned,
        PlotType::Surface,
        &[(Key::ArrowLeft, Modifiers::SHIFT)],
    );
    assert_eq!(panned.view.nav.sphere_rotation_y, start.sphere_rotation_y);
    assert_ne!(panned.view.nav.orbit_target, start.orbit_target);
}

#[test]
fn the_probe_takes_the_arrows_until_escape() {
    let mut app = OctantApp::default();
    let mut h = Harness::new(CANVAS);
    let mut run = run(&mut app, PlotType::Heatmap);
    h.key(Key::Enter, NONE, &mut run);
    assert_eq!(probe::position(&h.ctx), Some(CANVAS.center()));
    h.key(Key::ArrowRight, NONE, &mut run);
    h.key(Key::ArrowDown, NONE, &mut run);
    let moved = probe::position(&h.ctx).expect("the probe is on");
    assert!(moved.x > CANVAS.center().x && moved.y > CANVAS.center().y);
    h.key(Key::Escape, NONE, &mut run);
    assert_eq!(probe::position(&h.ctx), None);
    drop(run);
    assert_eq!(app.view.nav.heatmap_pan, Vec2::ZERO, "the view stayed put");
}

#[test]
fn arrows_move_the_crop_box_and_shift_resizes_it() {
    let mut app = OctantApp::default();
    app.export.show_crop_overlay = true;
    let start = app.export.roi_crop_box;
    press(&mut app, PlotType::Heatmap, &[(Key::ArrowRight, NONE)]);
    let moved = app.export.roi_crop_box;
    assert!(moved.u_min > start.u_min);
    assert!((moved.u_max - moved.u_min - (start.u_max - start.u_min)).abs() < 1e-5);
    press(
        &mut app,
        PlotType::Heatmap,
        &[(Key::ArrowRight, Modifiers::SHIFT)],
    );
    assert_eq!(app.export.roi_crop_box.u_min, moved.u_min);
    assert!(app.export.roi_crop_box.u_max > moved.u_max);
    assert_eq!(app.view.nav.heatmap_pan, Vec2::ZERO);
}

#[test]
fn keys_stay_with_another_focused_widget() {
    let mut app = OctantApp::default();
    let mut h = Harness::new(CANVAS);
    let field = egui::Id::unique("another widget");
    let mut run = |ui: &mut egui::Ui| {
        ui.interact(
            Rect::from_min_size(pos2(5.0, 5.0), vec2(20.0, 20.0)),
            field,
            egui::Sense::click(),
        );
        let response = ui.interact(CANVAS, canvas_id(), egui::Sense::drag());
        handle_canvas_keys(&mut app, ui, &response, CANVAS, PlotType::Heatmap);
    };
    h.settle(1, &mut run);
    h.ctx.memory_mut(|m| m.request_focus(field));
    h.key(Key::ArrowRight, NONE, &mut run);
    assert_eq!(app.view.nav.heatmap_pan, Vec2::ZERO);
}

#[test]
fn number_keys_start_3d_view_preset_tweens() {
    let mut app = OctantApp::default();
    press(&mut app, PlotType::Volume, &[(Key::Num2, NONE)]);
    for _ in 0..30 {
        app.view.nav.step_motion(0.016, CANVAS, PlotType::Volume);
    }
    assert!(app.view.nav.sphere_rotation_x.abs() < 1e-3);
    assert!((app.view.nav.sphere_rotation_y - std::f32::consts::FRAC_PI_2).abs() < 1e-3);
}

fn arrow(repeat: bool) -> Vec<egui::Event> {
    vec![egui::Event::Key {
        key: Key::ArrowRight,
        physical_key: None,
        pressed: true,
        repeat,
        modifiers: NONE,
    }]
}

#[test]
fn a_tap_held_within_the_repeat_delay_moves_one_step() {
    let mut app = OctantApp::default();
    let mut h = Harness::new(CANVAS);
    h.frame(arrow(false), &mut run(&mut app, PlotType::Heatmap));
    let one_step = app.view.nav.heatmap_pan;
    // The key stays down, but no OS repeat has come yet: nothing glides.
    h.settle(5, &mut run(&mut app, PlotType::Heatmap));
    assert_eq!(app.view.nav.heatmap_pan, one_step);
}

#[test]
fn held_arrow_repeat_uses_smooth_hold_not_step_jump() {
    let mut app = OctantApp::default();
    let mut h = Harness::new(CANVAS);
    // Frame 1: the press moves one STEP (40 pt).
    h.frame(arrow(false), &mut run(&mut app, PlotType::Heatmap));
    app.view.nav.heatmap_pan = Vec2::ZERO;
    // Frame 2: the OS repeat marks the key held: it glides HOLD_SPEED * dt
    // (~4 pt at 60 fps), never jumping by STEP.
    h.frame(arrow(true), &mut run(&mut app, PlotType::Heatmap));
    let dx = app.view.nav.heatmap_pan.x.abs();
    assert!(dx > 0.0 && dx < 15.0, "expected smooth hold, got {dx}");
    // Later frames keep gliding with no further repeat events.
    h.settle(1, &mut run(&mut app, PlotType::Heatmap));
    assert!(app.view.nav.heatmap_pan.x.abs() > dx);
}
