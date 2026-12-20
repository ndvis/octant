//! Geographic coastlines in a share link: `coastlines=on`, `coastlines=off`,
//! or colon-separated non-default options (`50m:rrggbbaa:2.5:full`).

use super::build::{pair, round};
use crate::app::OctantApp;
use crate::app::actions::{AppAction, CoastlineSetting, hex_rgba};
use crate::plots::{CoastlineLod, PlotType};

impl OctantApp {
    /// `coastlines=on` (or colon-separated non-default options such as
    /// `50m:ff0000ff:2:full`) when coastlines are drawn over `plot_type`.
    pub(super) fn coastlines_pair(&self, plot_type: PlotType, q: &mut String) {
        if !self.draws_coastlines(plot_type) {
            return;
        }
        let mut parts = Vec::new();
        match self.geo.coastline_current_lod {
            CoastlineLod::Lod110m => {}
            CoastlineLod::Lod50m => parts.push("50m".to_string()),
            CoastlineLod::Lod10m => parts.push("10m".to_string()),
        }
        if let Some(color) = self.geo.coastline_color {
            parts.push(hex_rgba(color));
        }
        let width = round(self.geo.coastline_line_width.clamp(1.0, 4.0), 1);
        if (width - 1.0).abs() > f32::EPSILON {
            parts.push(width.to_string());
        }
        if !self.geo.coastline_crop_to_data_domain {
            parts.push("full".to_string());
        }
        if parts.is_empty() {
            pair(q, "coastlines", "on");
        } else {
            pair(q, "coastlines", &parts.join(":"));
        }
    }
}

/// `SetCoastlines` from `coastlines=on|off|50m:rrggbbaa:width:full`.
pub(super) fn coastlines_action(value: Option<&str>) -> Option<AppAction> {
    let raw = value?.trim();
    if raw.is_empty() {
        return None;
    }
    if raw.eq_ignore_ascii_case("off") || raw.eq_ignore_ascii_case("false") || raw == "0" {
        return Some(AppAction::SetCoastlines {
            coastlines: CoastlineSetting {
                enabled: false,
                ..CoastlineSetting::default()
            },
        });
    }
    let mut setting = CoastlineSetting {
        enabled: true,
        ..CoastlineSetting::default()
    };
    let mut saw_part = false;
    let mut invalid: Option<String> = None;
    for part in raw.split(':').map(str::trim).filter(|p| !p.is_empty()) {
        saw_part = true;
        apply_token(part, &mut setting, &mut invalid);
    }
    if !saw_part {
        return None;
    }
    if let Some(bad) = invalid {
        setting.lod = Some(bad);
    }
    Some(AppAction::SetCoastlines {
        coastlines: setting,
    })
}

fn apply_token(part: &str, setting: &mut CoastlineSetting, invalid: &mut Option<String>) {
    let hex = part.strip_prefix('#').unwrap_or(part);
    if part.eq_ignore_ascii_case("on") || part.eq_ignore_ascii_case("true") {
        return;
    }
    if part.eq_ignore_ascii_case("110m")
        || part.eq_ignore_ascii_case("50m")
        || part.eq_ignore_ascii_case("10m")
    {
        setting.lod = Some(part.to_ascii_lowercase());
    } else if part.eq_ignore_ascii_case("full") || part.eq_ignore_ascii_case("uncropped") {
        setting.crop = Some(false);
    } else if part.eq_ignore_ascii_case("crop") || part.eq_ignore_ascii_case("cropped") {
        setting.crop = Some(true);
    } else if matches!(hex.len(), 6 | 8) && hex.bytes().all(|c| c.is_ascii_hexdigit()) {
        setting.color = Some(hex.to_ascii_lowercase());
    } else if let Ok(w) = part.parse::<f32>()
        && w.is_finite()
    {
        setting.width = Some(w);
    } else if invalid.is_none() {
        *invalid = Some(part.to_string());
    }
}
