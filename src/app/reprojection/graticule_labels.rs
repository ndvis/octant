//! The graticule's labels: each meridian's longitude where it crosses the
//! equator, or the visible part's bottom edge when the equator is out of view;
//! each parallel's latitude at the visible part's left edge, or at its western
//! end where it stops short of it (the outline of the world). Placed every frame
//! from the lines' samples through the display (`Reprojection::quad_of`), text
//! formatted into stack buffers; labels that would overlap the previous one of
//! their kind are skipped.

use egui::{Align2, FontId, Pos2, Rect};

use super::graticule::{LINE_SAMPLES, visible_key};
use crate::app::OctantApp;
use crate::i18n::number::Num;
use crate::i18n::stack_str;
use crate::plots::PlotType;

/// Gap between a label and the point it marks, in points.
const GAP: f32 = 3.0;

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

/// Where a parallel's label goes: inside the left edge of the `visible` part
/// where the parallel (`along`, west to east) crosses it, else just west of
/// its first visible point (where it stops at the world's outline).
pub(super) fn parallel_anchor(
    along: impl Iterator<Item = Pos2> + Clone,
    visible: Rect,
) -> Option<(Pos2, Align2)> {
    if let Some(y) = crossing(along.clone(), visible.left() + 1.0, true) {
        return Some((Pos2::new(visible.left() + GAP, y), Align2::LEFT_CENTER));
    }
    let p = along.clone().find(|p| visible.contains(*p))?;
    Some((p - egui::vec2(GAP, 0.0), Align2::RIGHT_CENTER))
}

/// Draws labels within the visible part, skipping one that would overlap the
/// previous of its kind.
struct Labels {
    painter: egui::Painter,
    color: egui::Color32,
    visible: Rect,
}

impl Labels {
    fn put(&self, anchor: Option<(Pos2, Align2)>, text: &str, last: &mut Option<Rect>) {
        let Some((pos, align)) = anchor else {
            return;
        };
        let font = FontId::proportional(10.0);
        let galley = self
            .painter
            .layout_no_wrap(text.to_owned(), font, self.color);
        let rect = align.anchor_size(pos, galley.size());
        let crowded = last.is_some_and(|l| l.expand(GAP).intersects(rect));
        if crowded || !self.visible.contains_rect(rect) {
            return;
        }
        self.painter.galley(rect.min, galley, self.color);
        *last = Some(rect);
    }
}

impl OctantApp {
    /// Draws the graticule's labels over the heatmap's `plot_rect` on the canvas.
    pub(crate) fn draw_graticule_labels(&self, ui: &egui::Ui, canvas: Rect, plot_rect: Rect) {
        let Some(r) = self.graticule_reprojection(PlotType::Heatmap) else {
            return;
        };
        let Some(key) = visible_key(r, plot_rect, canvas) else {
            return;
        };
        let visible = plot_rect.intersect(canvas);
        let screen = |lon: f64, lat: f64| {
            let (u, v) = r.quad_of((lon, lat))?;
            Some(plot_rect.min + egui::vec2(u, v) * plot_rect.size())
        };
        let step = key.step();
        let decimals = usize::from(step < 1.0) + usize::from(step < 0.1);
        let bounds = key.bounds();
        let at =
            |r: [f64; 2], k: usize| r[0] + (r[1] - r[0]) * k as f64 / (LINE_SAMPLES - 1) as f64;
        let label = Labels {
            painter: ui.painter().with_clip_rect(visible),
            color: ui.visuals().text_color(),
            visible,
        };
        let (meridians, parallels) = key.lines();
        let equator = screen(0.0, 0.0).filter(|p| visible.y_range().contains(p.y));
        let mut last = None;
        for lon in meridians {
            let mut buf = [0u8; 32];
            let text = degrees(&mut buf, lon, true, decimals);
            let along = (0..LINE_SAMPLES).filter_map(|k| screen(lon, at(bounds.lat, k)));
            let at_equator = equator.and_then(|_| screen(lon, 0.0));
            let anchor = meridian_anchor(equator.is_some(), at_equator, along, visible);
            label.put(anchor, text, &mut last);
        }
        let mut last = None;
        for lat in parallels {
            let mut buf = [0u8; 32];
            let text = degrees(&mut buf, lat, false, decimals);
            let along = (0..LINE_SAMPLES).filter_map(|k| screen(at(bounds.lon, k), lat));
            label.put(parallel_anchor(along, visible), text, &mut last);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{crossing, degrees};
    use egui::Pos2;

    #[test]
    fn a_polyline_crosses_a_line_where_it_passes_it() {
        let line = [
            Pos2::new(0.0, 0.0),
            Pos2::new(10.0, 10.0),
            Pos2::new(20.0, 10.0),
        ];
        assert_eq!(crossing(line.into_iter(), 5.0, false), Some(5.0));
        assert_eq!(crossing(line.into_iter(), 15.0, true), Some(10.0));
        assert_eq!(crossing(line.into_iter(), 20.0, false), None);
    }

    #[test]
    fn labels_name_their_hemisphere() {
        let mut buf = [0u8; 32];
        assert_eq!(degrees(&mut buf, -30.0, true, 0), "30°W");
        assert_eq!(degrees(&mut buf, 0.0, true, 0), "0°E");
        assert_eq!(degrees(&mut buf, 2.5, false, 1), "2.5°N");
        assert_eq!(degrees(&mut buf, -0.25, false, 2), "0.25°S");
    }
}

#[cfg(test)]
mod edge_tests {
    use super::{meridian_anchor, parallel_anchor};
    use crate::app::reprojection::{
        DataEdges, DisplayProjection as D, Reprojection, ReprojectionKey,
    };
    use egui::{Align2, Pos2, Rect, pos2};

    /// A global lon/lat grid in Robinson, its quad on `plot`.
    fn robinson_on(plot: Rect) -> impl Fn(f64, f64) -> Option<Pos2> {
        let edges = DataEdges {
            left: -180.0,
            right: 180.0,
            top: 90.0,
            bottom: -90.0,
        };
        let key = ReprojectionKey {
            proj4: "+proj=longlat +datum=WGS84 +no_defs".into(),
            edges,
            display: D::Robinson.proj4(),
            geographic: true,
        };
        let r = Reprojection::build(key, [64, 32]).unwrap_or_else(|| panic!("no reprojection"));
        move |lon, lat| {
            r.quad_of((lon, lat))
                .map(|(u, v)| plot.min + egui::vec2(u, v) * plot.size())
        }
    }

    #[test]
    fn whole_world_labels_sit_on_the_equator_and_the_outline() {
        let plot = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(400.0, 200.0));
        let screen = robinson_on(plot);
        // Meridians: below their equator point.
        let equator = screen(60.0, 0.0);
        let along = (0..=18).filter_map(|k| screen(60.0, -90.0 + 10.0 * f64::from(k)));
        let m = meridian_anchor(true, equator, along, plot);
        assert_eq!(m.map(|(_, a)| a), Some(Align2::CENTER_TOP));
        assert!(m.is_some_and(|(p, _)| (p.y - 103.0).abs() < 1.0), "{m:?}");
        // 60°N stops at the outline, well inside the plot's left edge.
        let along = (0..=36).filter_map(|k| screen(-180.0 + 10.0 * f64::from(k), 60.0));
        let p = parallel_anchor(along, plot);
        assert_eq!(p.map(|(_, a)| a), Some(Align2::RIGHT_CENTER));
        assert!(
            p.is_some_and(|(q, _)| (q.x - 37.3).abs() < 1.0 && (q.y - 26.5).abs() < 1.0),
            "{p:?}"
        );
    }

    #[test]
    fn zoomed_in_labels_sit_on_the_visible_edges() {
        // The plot four times the canvas, the canvas over Europe.
        let plot = Rect::from_min_size(pos2(-800.0, -100.0), egui::vec2(1600.0, 800.0));
        let screen = robinson_on(plot);
        let visible = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(400.0, 200.0));
        let along = (0..=180).filter_map(|k| screen(10.0, -90.0 + f64::from(k)));
        let m = meridian_anchor(false, None, along, visible);
        assert_eq!(
            m.map(|(p, a)| (p.y, a)),
            Some((197.0, Align2::CENTER_BOTTOM))
        );
        let along = (0..=360).filter_map(|k| screen(-180.0 + f64::from(k), 50.0));
        let p = parallel_anchor(along, visible);
        assert_eq!(p.map(|(p, a)| (p.x, a)), Some((3.0, Align2::LEFT_CENTER)));
    }
}
