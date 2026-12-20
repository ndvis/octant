//! The graticule's labels: each meridian's longitude where it crosses the
//! equator, or the visible part's bottom edge when the equator is out of view;
//! each parallel's latitude at the visible part's left edge, or at its western
//! end where it stops short of it (the outline of the world). Placed every frame
//! from the lines' samples through the display (`Reprojection::quad_of`), text
//! formatted into stack buffers; labels that would overlap the previous one of
//! their kind are skipped.

use egui::{Align2, Pos2, Rect};

use super::graticule::{LINE_SAMPLES, line_point};
use crate::app::OctantApp;
use crate::i18n::number::Num;
use crate::i18n::stack_str;
use crate::plots::PlotType;

/// Gap between a label's text and the point it marks, in points: room for
/// its backdrop (`draw_label_pill`, 3 points) and 3 more.
const GAP: f32 = 6.0;

/// Where a polyline of screen points first crosses the horizontal `y` (or,
/// with `vertical`, the vertical `x = y`): the other coordinate there.
pub(super) fn crossing(points: impl Iterator<Item = Pos2>, at: f32, vertical: bool) -> Option<f32> {
    let split = |p: Pos2| if vertical { (p.x, p.y) } else { (p.y, p.x) };
    let mut last: Option<(f32, f32)> = None;
    for p in points {
        let (a, b) = split(p);
        if let Some((a0, b0)) = last
            && (a0 - at) * (a - at) <= 0.0
            && a0 != a
        {
            return Some(b0 + (b - b0) * (at - a0) / (a - a0));
        }
        last = Some((a, b));
    }
    None
}

/// `value` degrees as `12°E`, `3.5°S`, with `decimals` places.
fn degrees(buf: &mut [u8], value: f64, longitude: bool, decimals: usize) -> &str {
    // An unwrapped longitude past 180° names its place within ±180°.
    let value = match value {
        v if longitude && v > 180.0 => v - 360.0,
        v if longitude && v < -180.0 => v + 360.0,
        v => v,
    };
    let suffix = match (longitude, value >= 0.0) {
        (true, true) => "°E",
        (true, false) => "°W",
        (false, true) => "°N",
        (false, false) => "°S",
    };
    let v = value.abs();
    stack_str(
        buf,
        format_args!("{}{suffix}", Num(format_args!("{v:.decimals$}"))),
    )
}

/// Where a meridian's label goes: below its point on the equator when the
/// equator is in view (`at_equator`), else where the meridian (`along`, south
/// to north) crosses the bottom edge of the `visible` part.
pub(super) fn meridian_anchor(
    equator_in_view: bool,
    at_equator: Option<Pos2>,
    along: impl Iterator<Item = Pos2>,
    visible: Rect,
) -> Option<(Pos2, Align2)> {
    if equator_in_view {
        return at_equator.map(|p| (p + egui::vec2(0.0, GAP), Align2::CENTER_TOP));
    }
    let x = crossing(along, visible.bottom() - 1.0, false)?;
    Some((Pos2::new(x, visible.bottom() - GAP), Align2::CENTER_BOTTOM))
}

/// Where a parallel's label goes, in order of preference: inside the left
/// edge of the `visible` part where the parallel (`along`, west to east)
/// crosses it; else just west of its first visible point (where it stops at
/// the world's outline), or just east of it when that does not fit.
pub(super) fn parallel_anchor(
    along: impl Iterator<Item = Pos2> + Clone,
    visible: Rect,
) -> [Option<(Pos2, Align2)>; 2] {
    if let Some(y) = crossing(along.clone(), visible.left() + 1.0, true) {
        return [
            Some((Pos2::new(visible.left() + GAP, y), Align2::LEFT_CENTER)),
            None,
        ];
    }
    let mut along = along;
    let Some(p) = along.find(|p| visible.contains(*p)) else {
        return [None, None];
    };
    [
        Some((p - egui::vec2(GAP, 0.0), Align2::RIGHT_CENTER)),
        Some((p + egui::vec2(GAP, 0.0), Align2::LEFT_CENTER)),
    ]
}

/// The decimals a label needs at `step` degrees (0.25 needs 2), at most 2.
fn decimals(step: f64) -> usize {
    (0..2)
        .find(|&d| {
            let scaled = step * 10f64.powi(d as i32);
            (scaled - scaled.round()).abs() < 1e-9
        })
        .unwrap_or(2)
}

/// Draws labels within the visible part, skipping one that would overlap the
/// previous of its kind.
struct Labels<'a> {
    painter: egui::Painter,
    /// The backdrop's colors, `None` when backdrops are off.
    backdrop: Option<&'a egui::Visuals>,
    color: egui::Color32,
    visible: Rect,
}

impl Labels<'_> {
    /// Draws `text` at the first of `anchors` where it fits uncrowded.
    fn put(&self, anchors: [Option<(Pos2, Align2)>; 2], text: &str, last: &mut Option<Rect>) {
        if anchors.iter().all(Option::is_none) {
            return;
        }
        let font = crate::ui::axes::tick_font();
        let galley = self
            .painter
            .layout_no_wrap(text.to_owned(), font, self.color);
        for (pos, align) in anchors.into_iter().flatten() {
            let rect = align.anchor_size(pos, galley.size());
            let pill = rect.expand(3.0);
            let crowded = last.is_some_and(|l| l.expand(3.0).intersects(pill));
            if crowded || !self.visible.contains_rect(pill) {
                continue;
            }
            if let Some(visuals) = self.backdrop {
                crate::ui::axes::draw_label_pill(visuals, &self.painter, rect);
            }
            self.painter.galley(rect.min, galley, self.color);
            *last = Some(pill);
            return;
        }
    }
}

impl OctantApp {
    /// Draws the graticule's labels over the heatmap's `plot_rect` on the canvas.
    pub(crate) fn draw_graticule_labels(&self, ui: &egui::Ui, canvas: Rect, plot_rect: Rect) {
        let Some(r) = self.graticule_reprojection(PlotType::Heatmap) else {
            return;
        };
        let Some(key) = self.geo.graticule.visible else {
            return;
        };
        let visible = plot_rect.intersect(canvas);
        let screen = |lon: f64, lat: f64| {
            let (u, v) = r.quad_of((lon, lat))?;
            Some(plot_rect.min + egui::vec2(u, v) * plot_rect.size())
        };
        let step = key.step();
        let decimals = decimals(step);
        let bounds = key.bounds();
        let label = Labels {
            painter: ui.painter().with_clip_rect(visible),
            backdrop: self
                .ui
                .layout
                .axis_style
                .label_backdrop
                .then_some(ui.visuals()),
            color: ui.visuals().text_color(),
            visible,
        };
        let (meridians, parallels) = key.lines();
        // At the box's middle longitude: 0° may be on a turned globe's far side.
        let middle = (bounds.lon[0] + bounds.lon[1]) / 2.0;
        let equator = screen(middle, 0.0).filter(|p| visible.y_range().contains(p.y));
        let mut last = None;
        for lon in meridians {
            let mut buf = [0u8; 32];
            let text = degrees(&mut buf, lon, true, decimals);
            let along = (0..LINE_SAMPLES).filter_map(|k| screen(lon, line_point(bounds.lat, k)));
            let at_equator = equator.and_then(|_| screen(lon, 0.0));
            let anchor = meridian_anchor(equator.is_some(), at_equator, along, visible);
            label.put([anchor, None], text, &mut last);
        }
        let mut last = None;
        for lat in parallels {
            let mut buf = [0u8; 32];
            let text = degrees(&mut buf, lat, false, decimals);
            let along = (0..LINE_SAMPLES).filter_map(|k| screen(line_point(bounds.lon, k), lat));
            label.put(parallel_anchor(along, visible), text, &mut last);
        }
    }
}

#[cfg(test)]
#[path = "graticule_labels_tests.rs"]
mod tests;
