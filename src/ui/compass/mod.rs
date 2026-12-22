//! Georeferenced compass rose on the canvas: shows cardinal orientation when
//! the active plot has a north-up CRS and horizontal spatial axes. Clicking the
//! dial on rotating 3D plots aligns the camera North-up; holding and dragging
//! turns the plot. Drawn during export capture too.

mod controls;
mod eligibility;
mod paint;
#[cfg(test)]
mod tests;

pub use eligibility::{is_georeferenced_plot, plot_supports_compass};

use crate::app::OctantApp;
use crate::plots::PlotType;
use crate::ui::drag_grip;

/// Outer radius of the compass dial, in points.
pub(super) const RADIUS: f32 = 24.0;
/// Inset from the canvas's top-right corner, in points.
const MARGIN: f32 = 16.0;

/// Compass orientation for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompassState {
    /// Clockwise angle of North from screen-up, in radians (`0.0` = up).
    pub north_angle: f32,
    /// Camera look bearing in whole degrees clockwise from North (`0..360`).
    pub bearing_deg: i32,
    /// Whether clicking/dragging the dial rotates the camera around vertical.
    pub interactive: bool,
}

/// Per-frame geometry and hover state shared between painting and controls.
#[derive(Clone, Copy, Debug)]
pub(super) struct CompassFrame {
    pub dial: egui::Rect,
    pub box_rect: egui::Rect,
    pub plot_type: PlotType,
    pub state: CompassState,
    pub hovered_controls: bool,
    pub hovered_dial: bool,
    pub dragging: bool,
    pub turning: bool,
}

/// Computes the compass state for `plot_type` and `rotation_y` (orbit yaw for
/// rotating ground plots, or `sphere_heading` for `PlotType::Sphere`).
pub fn compass_state(plot_type: PlotType, rotation_y: f32) -> CompassState {
    let interactive = compass_is_interactive(plot_type);
    let north_angle = if interactive { -rotation_y } else { 0.0 };
    CompassState {
        north_angle,
        bearing_deg: bearing_degrees(north_angle),
        interactive,
    }
}

/// Camera look bearing in whole degrees clockwise from North (`0..360`).
pub(super) fn bearing_degrees(north_angle: f32) -> i32 {
    let deg = (-north_angle).to_degrees().rem_euclid(360.0);
    (deg.round() as i32).rem_euclid(360)
}

/// The circular dial's bounding rect on `canvas_rect`: at `pos` (canvas fraction,
/// clamped so its hover controls stay inside the canvas) or the top-right corner
/// when `pos` is `None`. Returns `None` when the canvas is too small to hold it.
pub(super) fn dial_rect(canvas_rect: egui::Rect, pos: Option<egui::Pos2>) -> Option<egui::Rect> {
    let pad = RADIUS + controls::CONTROLS_EXPAND + 4.0;
    let min_side = 2.0 * (RADIUS + MARGIN).max(pad);
    if canvas_rect.width() < min_side || canvas_rect.height() < min_side {
        return None;
    }
    let default_center = egui::pos2(
        canvas_rect.right() - MARGIN - RADIUS,
        canvas_rect.top() + MARGIN + RADIUS,
    );
    let raw_center = pos.map_or(default_center, |f| drag_grip::from_fraction(f, canvas_rect));
    let safe = canvas_rect.shrink(pad);
    let center = egui::pos2(
        raw_center.x.clamp(safe.left(), safe.right()),
        raw_center.y.clamp(safe.top(), safe.bottom()),
    );
    Some(egui::Rect::from_center_size(
        center,
        egui::vec2(2.0 * RADIUS, 2.0 * RADIUS),
    ))
}

/// The dial's rect on `canvas_rect` while the compass shows, wherever it
/// was dragged (the loading chip keeps left of it).
pub fn shown_dial(app: &OctantApp, canvas_rect: egui::Rect) -> Option<egui::Rect> {
    (!app.hero_shown() && compass_visible(app, app.effective_canvas_plot_type()))
        .then(|| dial_rect(canvas_rect, app.ui.layout.compass_pos))
        .flatten()
}

fn compass_visible(app: &OctantApp, plot_type: PlotType) -> bool {
    app.ui.layout.compass_shown(plot_type) && is_georeferenced_plot(app, plot_type)
}

fn compass_is_interactive(plot_type: PlotType) -> bool {
    plot_type.has_rotating_ground() || plot_type == PlotType::Sphere
}

/// Pointer position only when the canvas or compass layer is topmost under it
/// (returns `None` when a foreground panel, popup, or colorbar covers the compass).
fn pointer_on_compass(ui: &egui::Ui, canvas_layer: egui::LayerId) -> Option<egui::Pos2> {
    let pos = ui.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.interact_pos()))?;
    let top = ui.ctx().layer_id_at(pos);
    let own = top == Some(canvas_layer) || controls::is_compass_layer(top);
    own.then_some(pos)
}

fn in_dial(pos: Option<egui::Pos2>, rect: egui::Rect) -> bool {
    pos.is_some_and(|p| p.distance(rect.center()) <= RADIUS + 2.0)
}

fn in_buttons(pos: Option<egui::Pos2>, controls_box: egui::Rect) -> bool {
    pos.is_some_and(|p| {
        controls::grip_rect(controls_box).contains(p)
            || controls::hide_rect(controls_box).contains(p)
    })
}

/// Whether the pointer is currently over the compass dial or its hover controls
/// (suppresses the hover card).
pub fn is_hovered(
    app: &OctantApp,
    ui: &egui::Ui,
    canvas_response: &egui::Response,
    canvas_rect: egui::Rect,
    plot_type: PlotType,
) -> bool {
    if !compass_visible(app, plot_type) {
        return false;
    }
    if controls::is_dragging(ui) || controls::is_turning(ui) {
        return true;
    }
    let Some(dial) = dial_rect(canvas_rect, app.ui.layout.compass_pos) else {
        return false;
    };
    let box_rect = controls::controls_rect(dial);
    pointer_on_compass(ui, canvas_response.layer_id).is_some_and(|p| box_rect.contains(p))
}

/// Reserves pointer press/drag events over the compass dial and its corner
/// controls before canvas orbit/pan runs. Passive hover does not block canvas
/// interactions (auto-rotate and wheel zoom keep working).
pub fn interact(
    app: &OctantApp,
    ui: &egui::Ui,
    canvas_response: &egui::Response,
    canvas_rect: egui::Rect,
    plot_type: PlotType,
) -> bool {
    if app.export.capturing() || !compass_visible(app, plot_type) {
        return false;
    }
    if controls::is_dragging(ui) || controls::is_turning(ui) {
        return true;
    }
    if canvas_response.dragged() {
        return false;
    }
    let Some(dial) = dial_rect(canvas_rect, app.ui.layout.compass_pos) else {
        return false;
    };
    let pos = pointer_on_compass(ui, canvas_response.layer_id);
    let box_rect = controls::controls_rect(dial);
    let active_press = ui.input(|i| i.pointer.primary_clicked() || i.pointer.primary_down());
    if !active_press {
        return false;
    }
    in_buttons(pos, box_rect) || (compass_is_interactive(plot_type) && in_dial(pos, dial))
}

/// Draws the compass rose (and its interactive dial / hover controls when not exporting).
pub fn draw_compass(
    app: &mut OctantApp,
    ui: &mut egui::Ui,
    canvas_response: &egui::Response,
    canvas_rect: egui::Rect,
    plot_type: PlotType,
) {
    if !compass_visible(app, plot_type) {
        return;
    }
    let Some(dial) = dial_rect(canvas_rect, app.ui.layout.compass_pos) else {
        return;
    };
    let box_rect = controls::controls_rect(dial);
    let exporting = app.export.capturing();
    let dragging = !exporting && controls::is_dragging(ui);
    let turning = !exporting && controls::is_turning(ui);
    let pos = (!exporting)
        .then(|| pointer_on_compass(ui, canvas_response.layer_id))
        .flatten();
    let hovered_controls = pos.is_some_and(|p| box_rect.contains(p));
    let hovered_dial =
        hovered_controls && in_dial(pos, dial) && !in_buttons(pos, box_rect) && !dragging;
    let angle = if plot_type == PlotType::Sphere {
        app.view.nav.sphere_heading
    } else {
        app.view.nav.sphere_rotation_y
    };
    let state = compass_state(plot_type, angle);
    let frame = CompassFrame {
        dial,
        box_rect,
        plot_type,
        state,
        hovered_controls,
        hovered_dial,
        dragging,
        turning,
    };
    paint::paint_dial(
        ui,
        canvas_rect,
        frame.dial,
        frame.state,
        hovered_dial || turning,
    );
    controls::show_controls(app, ui, canvas_rect, frame);
}
