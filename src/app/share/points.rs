//! A point cloud's settings in a share link, all written for a Points plot (so a receiver's
//! own settings never linger): `point_color=Intensity`, `point_size_by=none|<attribute>`,
//! `point_size=2`, `point_size_range=0.5..2` (with `point_size_by`) and `zscale=1`.

use super::build::{pair, round};
use super::values::numbers;
use crate::app::OctantApp;
use crate::app::actions::{AppAction, PointsSetting};
use crate::plots::PlotType;

impl OctantApp {
    /// The Points settings, when `plot_type` draws points.
    pub(super) fn points_pairs(&self, plot_type: PlotType, q: &mut String) {
        if plot_type != PlotType::Points {
            return;
        }
        let cfg = &self.view.plot_configs.points;
        pair(q, "point_color", &cfg.color_by);
        pair(q, "point_size_by", cfg.size_by.as_deref().unwrap_or("none"));
        pair(q, "point_size", &round(cfg.point_size, 2).to_string());
        if cfg.size_by.is_some() {
            let (lo, hi) = (round(cfg.size_min_factor, 2), round(cfg.size_max_factor, 2));
            pair(q, "point_size_range", &format!("{lo}..{hi}"));
        }
        pair(
            q,
            "zscale",
            &round(cfg.vertical_exaggeration, 2).to_string(),
        );
    }
}

/// `SetPointsStyle` from the points keys, when any is given.
pub(super) fn points_action(last: impl Fn(&str) -> Option<String>) -> Option<AppAction> {
    let number = |key: &str| last(key).and_then(|v| v.trim().parse().ok());
    let range = last("point_size_range").and_then(|r| numbers(&r));
    let points = PointsSetting {
        color_by: last("point_color"),
        size_by: last("point_size_by"),
        point_size: number("point_size"),
        size_min: range.map(|(lo, _)| lo),
        size_max: range.map(|(_, hi)| hi),
        z_scale: number("zscale"),
    };
    (points != PointsSetting::default()).then_some(AppAction::SetPointsStyle { points })
}
