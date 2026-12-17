//! Geographic coastline overlay settings, set as the Settings panel's
//! Coastlines controls set them (share links' `coastlines=...`), and the
//! display projection, as its Projection select sets it (`proj=...`).

use serde::{Deserialize, Serialize};

use super::style::rgba;
use super::{Done, Failure, Outcome};
use crate::app::OctantApp;
use crate::plots::CoastlineLod;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CoastlineSetting {
    /// Draws geographic coastlines over the plot.
    pub enabled: bool,
    /// Resolution: `110m`, `50m` or `10m`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lod: Option<String>,
    /// Line color as `rrggbbaa` (or `rrggbb`); theme default when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Line width, 1 to 4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    /// Clips coastlines to the dataset's spatial extent (default: true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<bool>,
}

impl OctantApp {
    /// Applies `s` to the geographic coastline overlay.
    pub(super) fn set_coastlines(&mut self, s: &CoastlineSetting) -> Outcome {
        if !s.enabled {
            self.show_coastlines = false;
            self.cancel_coastline_load();
            return Ok(Done::CoastlinesSet);
        }
        let color = match s.color.as_deref() {
            Some(hex) => Some(rgba(hex).ok_or_else(|| bad_coastline(hex))?),
            None => None,
        };
        let width = match s.width {
            Some(w) if w.is_finite() => w.clamp(1.0, 4.0),
            Some(w) => return Err(bad_coastline(&w.to_string())),
            None => 1.0,
        };
        let lod = match s.lod.as_deref().map(str::trim) {
            None => CoastlineLod::Lod110m,
            Some(t) if t.eq_ignore_ascii_case("110m") => CoastlineLod::Lod110m,
            Some(t) if t.eq_ignore_ascii_case("50m") => CoastlineLod::Lod50m,
            Some(t) if t.eq_ignore_ascii_case("10m") => CoastlineLod::Lod10m,
            Some(other) => return Err(bad_coastline(other)),
        };
        self.show_coastlines = true;
        self.coastline_color = color;
        self.coastline_line_width = width;
        self.coastline_crop_to_data_domain = s.crop.unwrap_or(true);
        self.reload_coastline_lod(lod);
        Ok(Done::CoastlinesSet)
    }
}

/// The centre in `orthographic,<lon>,<lat>` (`OctantApp::orthographic_id`).
fn orthographic_centre(id: &str) -> Option<(f64, f64)> {
    let (name, centre) = id.trim().split_once(',')?;
    let (lon, lat) = centre.split_once(',')?;
    let number = |s: &str| s.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    let named = name.eq_ignore_ascii_case("orthographic");
    named.then(|| Some((number(lon)?, number(lat)?))).flatten()
}

fn bad_coastline(value: &str) -> Failure {
    Failure::NoValue {
        dim: "coastlines".to_string(),
        value: value.to_string(),
    }
}

impl OctantApp {
    /// Draws heatmaps of georeferenced data in `id` (`native`, `lonlat`,
    /// `equalearth`, `robinson`, `mollweide`, or an EPSG code, proj string or
    /// WKT), as the Settings panel's Projection select and field do.
    pub(super) fn set_projection(&mut self, id: &str) -> Outcome {
        use crate::app::reprojection::DisplayProjection as D;
        if let Some(centre) = orthographic_centre(id) {
            self.choose_orthographic(Some(centre));
            return Ok(Done::ProjectionSet);
        }
        match D::from_id(id) {
            Some(D::Orthographic) => self.choose_orthographic(None),
            Some(projection) => self.display_projection = projection,
            None => {
                self.choose_custom_projection(id)
                    .map_err(|_| Failure::NoValue {
                        dim: "proj".to_string(),
                        value: id.to_string(),
                    })?;
            }
        }
        Ok(Done::ProjectionSet)
    }
}
