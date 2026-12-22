//! Keys on the plot, while nothing or the canvas holds focus: the arrows pan
//! a 2D plot or orbit a 3D one (Shift pans further, or pans in 3D), `+` and
//! `-` zoom, `0` resets the view, `1`-`4` turn a 3D plot to the front,
//! side, top or isometric view. An arrow held past the OS repeat delay
//! glides the view instead of stepping it. Enter starts the keyboard probe, whose
//! cursor the arrows then move cell by cell; with the crop box shown they
//! move it, and Shift+arrows resize it. Every move goes through the plot
//! type's controller, as a drag, pan or zoom by the pointer would.

use crate::app::controllers::controller_for;
use crate::app::{CameraPreset, OctantApp};
use crate::plots::PlotType;
use crate::ui::hover::probe;
use crate::ui::keyboard::dispatch::Gate;
use crate::ui::keyboard::focus;
use crate::ui::keyboard::keymap::{self, Action, CanvasAction, Scope};
use egui::{Key, Pos2, Rect, Vec2};

/// Points one arrow press pans a plot or orbits a 3D one.
const STEP: f32 = 40.0;
/// Continuous pan/orbit speed (points per second) while holding an arrow key.
const HOLD_SPEED: f32 = 240.0;
/// How much further Shift moves a 2D plot or the probe.
const FAST: f32 = 4.0;
/// Zoom factor of one `+` press.
const ZOOM: f32 = 1.25;
/// Points one arrow press moves the probe over a 3D plot.
const PROBE_STEP_3D: f32 = 8.0;

/// Runs this frame's canvas keys; call after the pointer's interactions.
pub fn handle_canvas_keys(
    app: &mut OctantApp,
    ui: &egui::Ui,
    response: &egui::Response,
    rect: Rect,
    plot_type: PlotType,
) {
    let ctx = ui.ctx();
    // The probe drives the hover card: gone with it, or once the mouse moves.
    if !app.ui.layout.show_hover_card || ctx.input(|i| i.pointer.delta() != Vec2::ZERO) {
        probe::stop(ctx);
    }
    let gate = Gate::new(app, ctx, true);
    if !gate.allows(Scope::Canvas) {
        return;
    }
    if response.has_focus() {
        focus::claim_arrows(ctx, response.id);
    }
    let probe_at = probe::position(ctx);
    let mut fresh_arrow = false;
    let mut moved = false;
    if keymap::any_pressed(ctx) {
        let take = |action| keymap::take_action(ctx, Action::Canvas(action), |s| gate.allows(s));
        if take(CanvasAction::ToggleProbe).is_some() && app.ui.layout.show_hover_card {
            probe::toggle(ctx, response.hover_pos().unwrap_or_else(|| rect.center()));
        }
        if take(CanvasAction::LeaveProbe).is_some() {
            match probe_at {
                Some(_) => probe::stop(ctx),
                None => response.surrender_focus(),
            }
        }
        (moved, fresh_arrow) = arrow_presses(app, ctx, gate, rect, plot_type, probe_at.is_some());
        if plot_type.is_3d() && !app.export.show_crop_overlay && probe_at.is_none() {
            moved |= preset_keys(app, take);
        }
        let anchor = probe_at.unwrap_or_else(|| rect.center());
        moved |= zoom_keys(app, take, anchor, rect, plot_type);
        app.view.nav.view_interacting |= moved;
        ctx.request_repaint();
    }
    if !moved && !fresh_arrow && !app.export.show_crop_overlay && probe_at.is_none() {
        handle_held_arrows(app, ctx, rect, plot_type);
    }
}

/// This frame's arrow presses: a fresh press moves one step; an OS key-repeat
/// marks the key held (the glide takes over), except for the probe and the
/// crop box, which step on every repeat. `(view moved, fresh arrow)`.
fn arrow_presses(
    app: &mut OctantApp,
    ctx: &egui::Context,
    gate: Gate,
    rect: Rect,
    plot_type: PlotType,
    probing: bool,
) -> (bool, bool) {
    let (mut moved, mut fresh) = (false, false);
    for (action, alt) in [(CanvasAction::Move, false), (CanvasAction::MoveAlt, true)] {
        let Some((direction, repeat)) =
            keymap::take_action_with_repeat(ctx, Action::Canvas(action), |s| gate.allows(s))
        else {
            continue;
        };
        if !repeat || probing || app.export.show_crop_overlay {
            moved |= arrow(app, ctx, direction, alt, rect, plot_type, probing);
            fresh = true;
        }
        set_held(ctx, repeat && !probing && !app.export.show_crop_overlay);
    }
    (moved, fresh)
}

/// Whether an arrow is held past the OS repeat delay: a tap then moves one
/// step only, however long the key stays down within that delay.
fn held_id() -> egui::Id {
    egui::Id::unique("canvas_arrow_held")
}

fn is_held(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(held_id()).unwrap_or(false))
}

fn set_held(ctx: &egui::Context, held: bool) {
    // Only write when changed: `insert_temp` boxes the value.
    if is_held(ctx) != held {
        ctx.data_mut(|d| d.insert_temp(held_id(), held));
    }
}

/// Smooth continuous frame-rate-independent pan/orbit while arrow keys are held.
fn handle_held_arrows(app: &mut OctantApp, ctx: &egui::Context, rect: Rect, plot_type: PlotType) {
    let (dir, shift, dt) = ctx.input(|i| {
        if i.modifiers.command || i.modifiers.ctrl || i.modifiers.alt {
            return (Vec2::ZERO, false, 0.0);
        }
        let d = [
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::ArrowUp,
            Key::ArrowDown,
        ]
        .into_iter()
        .filter(|&k| i.key_down(k))
        .filter_map(keymap::arrow_direction)
        .fold(Vec2::ZERO, |a, d| a + d);
        (d, i.modifiers.shift, i.stable_dt.clamp(1.0 / 240.0, 0.05))
    });
    if dir == Vec2::ZERO {
        set_held(ctx, false);
        return;
    }
    if !is_held(ctx) {
        return;
    }
    move_view(
        app,
        -dir.normalized() * HOLD_SPEED * dt,
        shift,
        rect,
        plot_type,
    );
    app.view.nav.view_interacting = true;
    ctx.request_repaint();
}

/// Moves the view by `delta` points as an arrow does: orbits a 3D plot, pans
/// it with `alt` (Shift); pans a 2D plot, `FAST` times further with `alt`.
fn move_view(app: &mut OctantApp, delta: Vec2, alt: bool, rect: Rect, plot_type: PlotType) {
    let controller = controller_for(plot_type);
    app.view.nav.motion.cancel();
    if plot_type.is_3d() && !alt {
        controller.handle_drag(&mut app.view.nav, delta);
    } else {
        let far = if alt && !plot_type.is_3d() { FAST } else { 1.0 };
        controller.handle_pan(&mut app.view.nav, delta * far, rect);
    }
}

/// Number keys `1`..`4` smoothly tween a 3D plot to Front/Side/Top/Isometric views.
fn preset_keys(app: &mut OctantApp, take: impl Fn(CanvasAction) -> Option<Vec2>) -> bool {
    for preset in [
        CameraPreset::Front,
        CameraPreset::Side,
        CameraPreset::Top,
        CameraPreset::Isometric,
    ] {
        if take(CanvasAction::Preset(preset)).is_some() {
            app.view.nav.sphere_auto_rotate = false;
            app.view.nav.start_preset_tween(preset);
            return true;
        }
    }
    false
}

/// `+` and `-` zoom about `anchor` on the canvas at `rect` showing
/// `plot_type`, `0` resets the view; whether the view moved.
fn zoom_keys(
    app: &mut OctantApp,
    take: impl Fn(CanvasAction) -> Option<Vec2>,
    anchor: Pos2,
    rect: Rect,
    plot_type: PlotType,
) -> bool {
    let controller = controller_for(plot_type);
    let mut moved = false;
    let zooms = [
        (CanvasAction::ZoomIn, ZOOM),
        (CanvasAction::ZoomOut, 1.0 / ZOOM),
    ];
    for (action, factor) in zooms {
        if take(action).is_some() {
            app.view.nav.motion.cancel();
            controller.handle_zoom(&mut app.view.nav, factor, anchor, rect);
            moved = true;
        }
    }
    if take(CanvasAction::ResetView).is_some() {
        controller.reset_view(&mut app.view.nav);
        moved = true;
    }
    moved
}

/// An arrow press (`alt` with Shift) in `direction` on the canvas at `rect`
/// showing `plot_type` (`probing` while the probe is on): moves the crop
/// box, else the probe, else the view; whether the view moved.
fn arrow(
    app: &mut OctantApp,
    ctx: &egui::Context,
    direction: Vec2,
    alt: bool,
    rect: Rect,
    plot_type: PlotType,
    probing: bool,
) -> bool {
    if app.export.show_crop_overlay {
        crate::ui::crop_overlay::keys::nudge(&mut app.export.roi_crop_box, direction, alt, rect);
        false
    } else if probing {
        let step = probe_step(app, rect, plot_type) * if alt { FAST } else { 1.0 };
        probe::step(ctx, direction * step, rect);
        false
    } else {
        // The view turns or pans toward the arrow, as dragging the other way.
        move_view(app, -direction * STEP, alt, rect, plot_type);
        true
    }
}

/// One probe step: a data cell of a 2D plot as drawn, else a few points.
fn probe_step(app: &OctantApp, canvas_rect: Rect, plot_type: PlotType) -> Vec2 {
    let matrix = app.layers.base.data.matrix.as_ref();
    match matrix.filter(|_| !plot_type.is_3d()) {
        Some(m) if m.width > 0 && m.height > 0 => {
            let plot = super::compute_viewport_uniforms(app, canvas_rect, plot_type).plot_rect;
            let cells = Vec2::new(m.width as f32, m.height as f32);
            (plot.size() / cells).max(Vec2::splat(1.0))
        }
        _ => Vec2::splat(PROBE_STEP_3D),
    }
}
