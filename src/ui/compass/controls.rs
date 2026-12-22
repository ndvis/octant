//! Compass interaction and hover controls:
//! - On rotating 3D plots (`Points`, `Surface`), the dial's `Order::Middle` Area
//!   is always mounted so touch taps and touch drags hit it without prior hover.
//! - On hover or while dragging, the top-left drag grip (double-click resets to
//!   top-right) and bottom-right hide button appear in `Order::Middle`.
//! - Never mounted during export capture.

use std::f32::consts::{PI, TAU};

use crate::app::OctantApp;
use crate::i18n::{HoverKey, SettingsKey, fill, tr};
use crate::ui::drag_grip;
use crate::ui::icons::{Icon, IconSize, ToolbarButton};
use egui::{CursorIcon, Id, LayerId, Order, Pos2, Rect, Sense, Vec2};

use super::{CompassFrame, CompassState};

const ICON: IconSize = IconSize::Sm;
/// Side of a compact corner control button.
pub(super) const CONTROL: f32 = ToolbarButton::side(ICON);
/// Extra reach outside the dial circle so the two corner buttons sit clear of labels.
pub(super) const CONTROLS_EXPAND: f32 = CONTROL * 0.55;
/// Minimum pointer distance from dial center (points) to compute a stable drag angle.
const MIN_TURN_RADIUS: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default)]
struct TurnState {
    active: bool,
    last_angle: Option<f32>,
}

fn dial_area_id() -> Id {
    Id::unique("octant_compass_dial")
}

fn grip_area_id() -> Id {
    Id::unique("octant_compass_grip")
}

fn hide_area_id() -> Id {
    Id::unique("octant_compass_hide")
}

/// Whether `layer` is one of the compass's own `Order::Middle` Areas.
pub(super) fn is_compass_layer(layer: Option<LayerId>) -> bool {
    matches!(
        layer,
        Some(l) if l == LayerId::new(Order::Middle, dial_area_id())
            || l == LayerId::new(Order::Middle, grip_area_id())
            || l == LayerId::new(Order::Middle, hide_area_id())
    )
}

fn dragging_id() -> Id {
    Id::unique("octant_compass_dragging")
}

fn turning_id() -> Id {
    Id::unique("octant_compass_turning")
}

/// Whether the compass's drag grip is currently held.
pub(super) fn is_dragging(ui: &egui::Ui) -> bool {
    ui.data(|d| d.get_temp::<bool>(dragging_id()).unwrap_or(false))
}

/// Whether the compass wheel is currently being turned by drag.
pub(super) fn is_turning(ui: &egui::Ui) -> bool {
    ui.data(|d| {
        d.get_temp::<TurnState>(turning_id())
            .is_some_and(|t| t.active)
    })
}

/// Bounding box encompassing the dial and its two corner hover controls.
pub(super) fn controls_rect(dial: Rect) -> Rect {
    dial.expand(CONTROLS_EXPAND)
}

/// Top-left drag grip rect inside `controls`.
pub(super) fn grip_rect(controls: Rect) -> Rect {
    Rect::from_min_size(controls.min, Vec2::splat(CONTROL))
}

/// Bottom-right hide button rect inside `controls`.
pub(super) fn hide_rect(controls: Rect) -> Rect {
    Rect::from_min_size(controls.max - Vec2::splat(CONTROL), Vec2::splat(CONTROL))
}

/// Clockwise angle of `pos` from screen-up around `center`, or `None` too close to center.
pub(super) fn pointer_angle(pos: Pos2, center: Pos2) -> Option<f32> {
    let d = pos - center;
    (d.length() >= MIN_TURN_RADIUS).then(|| d.x.atan2(-d.y))
}

/// Wraps an angular delta in radians to `(-π, π]`.
pub(super) fn wrap_pi(delta: f32) -> f32 {
    let mut a = (delta + PI).rem_euclid(TAU) - PI;
    if a <= -PI {
        a += TAU;
    }
    a
}

/// Mounts the dial interaction Area (always on interactive plots so touch
/// taps/drags work without prior hover) and the corner controls Area on hover.
pub(super) fn show_controls(
    app: &mut OctantApp,
    ui: &egui::Ui,
    canvas_rect: Rect,
    frame: CompassFrame,
) {
    if !frame.state.interactive && frame.turning {
        ui.data_mut(|d| d.insert_temp(turning_id(), TurnState::default()));
    }
    if app.export.capturing() {
        return;
    }
    if frame.state.interactive || frame.hovered_dial {
        show_dial_area(app, ui, frame);
    }
    if frame.hovered_controls || frame.dragging || frame.turning {
        show_corner_controls(app, ui, canvas_rect, frame);
    }
}

fn middle_area(id: Id, pos: Pos2) -> egui::Area {
    egui::Area::new(id)
        .order(Order::Middle)
        .interactable(true)
        .fade_in(false)
        .fixed_pos(pos)
}

fn show_dial_area(app: &mut OctantApp, ui: &egui::Ui, frame: CompassFrame) {
    let sense = if frame.state.interactive {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    middle_area(dial_area_id(), frame.dial.min).show(ui.ctx(), |ui| {
        ui.set_min_size(frame.dial.size());
        let dial_resp = ui.interact(frame.dial, Id::unique("octant_compass_tip"), sense);
        let turning_now = frame.state.interactive
            && !frame.dragging
            && handle_dial_turn(app, ui, &dial_resp, frame);
        if frame.hovered_dial && !turning_now {
            show_dial_tooltip(dial_resp, frame.state);
        }
    });
}

fn show_corner_controls(
    app: &mut OctantApp,
    ui: &egui::Ui,
    canvas_rect: Rect,
    frame: CompassFrame,
) {
    let grip = middle_area(grip_area_id(), grip_rect(frame.box_rect).min)
        .show(ui.ctx(), |ui| ui.add(drag_grip::button(ICON)))
        .inner;
    let hide = middle_area(hide_area_id(), hide_rect(frame.box_rect).min)
        .show(ui.ctx(), |ui| {
            let btn = ToolbarButton::new(Icon::Eye, tr(SettingsKey::HideCompassHover))
                .compact(true)
                .icon_size(ICON);
            ui.add(btn)
        })
        .inner;
    apply_corner_actions(app, ui, &grip, &hide, frame, canvas_rect);
}

fn apply_corner_actions(
    app: &mut OctantApp,
    ui: &egui::Ui,
    grip: &egui::Response,
    hide: &egui::Response,
    frame: CompassFrame,
    canvas_rect: Rect,
) {
    let held = grip.dragged() || grip.is_pointer_button_down_on();
    let action = drag_grip::action(grip);
    app.ui.layout.compass_pos = drag_grip::apply(
        app.ui.layout.compass_pos,
        action,
        frame.dial.center(),
        canvas_rect,
    );
    if hide.clicked() {
        *app.ui.layout.compass_shown_mut(frame.plot_type) = false;
        ui.data_mut(|d| {
            d.insert_temp(dragging_id(), false);
            d.insert_temp(turning_id(), TurnState::default());
        });
    } else {
        ui.data_mut(|d| d.insert_temp(dragging_id(), held));
    }
}

fn handle_dial_turn(
    app: &mut OctantApp,
    ui: &egui::Ui,
    dial_resp: &egui::Response,
    frame: CompassFrame,
) -> bool {
    let center = frame.dial.center();
    let mut turn: TurnState = ui.data(|d| d.get_temp(turning_id())).unwrap_or_default();
    let held = dial_resp.dragged() || dial_resp.is_pointer_button_down_on();
    let pointer = ui.input(|i| i.pointer.interact_pos());

    if dial_resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if let Some(angle) = pointer.and_then(|p| pointer_angle(p, center)) {
            if let Some(prev) = turn.last_angle {
                let d = wrap_pi(angle - prev);
                if frame.plot_type == crate::plots::PlotType::Sphere {
                    app.view.nav.turn_heading(-d);
                } else {
                    app.view.nav.sphere_rotation_y -= d;
                }
            }
            turn.last_angle = Some(angle);
        }
        app.view.nav.sphere_auto_rotate = false;
        app.view.nav.view_interacting = true;
    } else if held {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if turn.last_angle.is_none() {
            turn.last_angle = pointer.and_then(|p| pointer_angle(p, center));
        }
    } else {
        if dial_resp.clicked() {
            if frame.plot_type == crate::plots::PlotType::Sphere {
                app.view.nav.start_sphere_north_tween();
            } else if app.view.nav.motion.params.enabled {
                app.view.nav.start_yaw_tween(0.0);
            } else {
                app.view.nav.sphere_rotation_y = 0.0;
            }
            app.view.nav.sphere_auto_rotate = false;
            ui.ctx().request_repaint();
        } else if frame.hovered_dial {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        turn.last_angle = None;
    }
    turn.active = held;
    ui.data_mut(|d| d.insert_temp(turning_id(), turn));
    held
}

fn show_dial_tooltip(dial_resp: egui::Response, state: CompassState) {
    let mut buf = [0u8; 192];
    let text = if state.interactive {
        fill(
            &mut buf,
            tr(HoverKey::CompassAlignNorth),
            &[&state.bearing_deg],
        )
    } else {
        tr(HoverKey::CompassNorth)
    };
    dial_resp.on_hover_text(text);
}
