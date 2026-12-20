//! `SetPointsStyle`: a point cloud's colour and size attributes, point size, size range and
//! Z-scale, as the Points settings set them.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::style::no_value;
use super::{Done, Outcome};
use crate::app::{OctantApp, PointsPlotConfig as Config};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PointsSetting {
    /// The point attribute colouring the points (`Z`, `Intensity`, `Classification`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_by: Option<String>,
    /// The point attribute sizing the points ("Scale by value"), or `none`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_by: Option<String>,
    /// Point size on screen, 1 to 16 pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point_size: Option<f32>,
    /// Smallest size factor while sized by an attribute, 0.1 to 2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_min: Option<f32>,
    /// Largest size factor while sized by an attribute, 0.5 to 5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_max: Option<f32>,
    /// Vertical exaggeration (Z-scale), 0.1 to 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z_scale: Option<f32>,
}

impl OctantApp {
    /// The Points settings `s` gives, for the selected dataset (a link sets them before it
    /// plots); an attribute its points lack changes nothing.
    pub(super) fn set_points_style(&mut self, s: &PointsSetting) -> Outcome {
        let meta = self.selected.metadata.as_ref();
        let attributes = crate::app::pipeline::points::point_attributes_of(meta);
        let known = |key: &str, name: &str| {
            let found = attributes.iter().any(|a| a == name);
            if found {
                Ok(name.to_owned())
            } else {
                Err(no_value(key, name))
            }
        };
        let color_by = s.color_by.as_deref().map(|c| known("color_by", c.trim()));
        let size_by = s.size_by.as_deref().map(|v| match v.trim() {
            n if n.eq_ignore_ascii_case("none") => Ok(None),
            n => known("size_by", n).map(Some),
        });
        let (color_by, size_by) = (color_by.transpose()?, size_by.transpose()?);
        let cfg = &mut self.view.plot_configs.points;
        if let Some(c) = color_by {
            cfg.color_by = c;
        }
        if let Some(v) = size_by {
            cfg.size_by = v;
        }
        let set = |slot: &mut f32, v: Option<f32>, range: RangeInclusive<f32>| {
            if let Some(v) = v.filter(|v| v.is_finite()) {
                *slot = v.clamp(*range.start(), *range.end());
            }
        };
        set(&mut cfg.point_size, s.point_size, Config::POINT_SIZE);
        set(
            &mut cfg.size_min_factor,
            s.size_min,
            Config::SIZE_MIN_FACTOR,
        );
        set(
            &mut cfg.size_max_factor,
            s.size_max,
            Config::SIZE_MAX_FACTOR,
        );
        set(&mut cfg.vertical_exaggeration, s.z_scale, Config::Z_SCALE);
        Ok(Done::ColorStyleSet)
    }
}
