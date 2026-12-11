//! Vector rendering of the circular compass rose: theme-adaptive dial,
//! intercardinal ticks, zero-allocation tapered needle, and translated cardinal labels.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use crate::i18n::{HoverKey, tr};
use crate::ui::icons::IconTone;

use super::{CompassState, RADIUS};

/// Draws the compass rose inside `rect`, clipped to `canvas_rect`.
pub(super) fn paint_dial(
    ui: &egui::Ui,
    canvas_rect: egui::Rect,
    rect: egui::Rect,
    state: CompassState,
    hovered: bool,
) {
    let visuals = ui.visuals();
    let painter = ui.painter().with_clip_rect(canvas_rect);
    let center = rect.center();
    let lit = hovered && state.interactive;
    let border = if lit {
        visuals.widgets.hovered.fg_stroke.color
    } else {
        visuals.widgets.noninteractive.bg_stroke.color
    };
    let north = north_accent(visuals);
    let south = visuals.weak_text_color();

    painter.circle(
        center,
        RADIUS,
        visuals.extreme_bg_color.gamma_multiply(0.78),
        egui::Stroke::new(if lit { 1.4 } else { 1.0 }, border),
    );
    paint_intercardinal_ticks(&painter, center, state.north_angle, south);
    paint_needle(
        &painter,
        center,
        state.north_angle,
        north,
        south,
        visuals.panel_fill,
    );
    paint_cardinal_labels(
        &painter,
        center,
        state.north_angle,
        north,
        visuals.text_color(),
    );
}

/// Theme-adapted North accent: light mode keeps the crisp error crimson; dark
/// mode tones down Octant's coral error tone slightly so it stays vivid without glare.
fn north_accent(visuals: &egui::Visuals) -> egui::Color32 {
    if visuals.dark_mode {
        IconTone::Error
            .color(visuals)
            .lerp_to_gamma(visuals.panel_fill, 0.10)
    } else {
        visuals.error_fg_color
    }
}

/// Converts a clockwise angle from screen-up into a unit direction in egui screen space.
fn dir(angle: f32) -> egui::Vec2 {
    let (s, c) = angle.sin_cos();
    egui::vec2(s, -c)
}

fn paint_intercardinal_ticks(
    painter: &egui::Painter,
    center: egui::Pos2,
    north_angle: f32,
    color: egui::Color32,
) {
    let inner = RADIUS - 4.5;
    let outer = RADIUS - 1.5;
    let stroke = egui::Stroke::new(1.0, color.gamma_multiply(0.55));
    for i in 0..4 {
        let a = north_angle + FRAC_PI_4 + (i as f32) * FRAC_PI_2;
        let d = dir(a);
        painter.line_segment([center + d * inner, center + d * outer], stroke);
    }
}

/// Draws a tapered diamond needle using zero-allocation line segments.
fn paint_needle(
    painter: &egui::Painter,
    center: egui::Pos2,
    north_angle: f32,
    north_color: egui::Color32,
    south_color: egui::Color32,
    pivot_fill: egui::Color32,
) {
    let n = dir(north_angle);
    paint_tapered_half(painter, center, n, north_color);
    paint_tapered_half(painter, center, -n, south_color);
    painter.circle_filled(center, 1.5, pivot_fill);
}

fn paint_tapered_half(
    painter: &egui::Painter,
    center: egui::Pos2,
    axis: egui::Vec2,
    color: egui::Color32,
) {
    const STEPS: usize = 6;
    const BASE_WIDTH: f32 = 5.4;
    let tip_len = RADIUS * 0.42;
    for i in 0..STEPS {
        let t0 = i as f32 / STEPS as f32;
        let t1 = (i + 1) as f32 / STEPS as f32;
        let width = (BASE_WIDTH * (1.0 - 0.5 * (t0 + t1))).max(1.0);
        painter.line_segment(
            [
                center + axis * (t0 * tip_len),
                center + axis * (t1 * tip_len),
            ],
            egui::Stroke::new(width, color),
        );
    }
}

fn paint_cardinal_labels(
    painter: &egui::Painter,
    center: egui::Pos2,
    north_angle: f32,
    north_color: egui::Color32,
    label_color: egui::Color32,
) {
    let label_r = RADIUS * 0.72;
    let cardinals = [
        (tr(HoverKey::CompassN), 0.0, north_color, 10.0),
        (tr(HoverKey::CompassE), FRAC_PI_2, label_color, 9.0),
        (tr(HoverKey::CompassS), PI, label_color, 9.0),
        (tr(HoverKey::CompassW), 3.0 * FRAC_PI_2, label_color, 9.0),
    ];
    for (text, offset, color, base_size) in cardinals {
        let size = if text.chars().count() > 1 {
            base_size - 1.5
        } else {
            base_size
        };
        let pos = center + dir(north_angle + offset) * label_r;
        painter.text(
            pos,
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(size),
            color,
        );
    }
}
