//! The orthographic display (`plans/PROJECTION_CHOICE_PLAN.md` phase 6): the
//! hemisphere around a centre, drawn by `display.wgsl`. Panning turns it: the
//! point a pan brings under the canvas centre becomes the centre and the pan
//! goes back to zero, so dragging spins the globe; only the shaders' centre
//! changes (`HeatmapRenderer::set_display_centre`), no table is built.

use std::sync::Arc;

use crate::app::OctantApp;
use crate::plots::PlotType;
use crate::plots::display_projection::GpuDisplay;

/// What starts the proj string of an orthographic centre (`OrthoCentre::proj4`).
const PREFIX: &str = "+proj=ortho +lat_0=";
/// How close to the limb a pan may bring the centre (Earth radii).
const LIMB: f64 = 0.999;

/// The orthographic display's centre and its proj string, made once per centre.
#[derive(Debug, Clone, PartialEq)]
pub struct OrthoCentre {
    pub lon: f64,
    pub lat: f64,
    pub proj4: Arc<str>,
}

impl Default for OrthoCentre {
    fn default() -> Self {
        Self::new(0.0, 0.0)
    }
}

impl OrthoCentre {
    /// The centre at `lon`, `lat` (degrees; latitude clamped, longitude wrapped).
    pub fn new(lon: f64, lat: f64) -> Self {
        let lon = (lon + 180.0).rem_euclid(360.0) - 180.0;
        let lat = lat.clamp(-90.0, 90.0);
        let proj4 = format!("{PREFIX}{lat} +lon_0={lon} +R=6378137 +units=m +no_defs");
        Self {
            lon,
            lat,
            proj4: proj4.into(),
        }
    }
}

/// The GPU display an orthographic centre's proj string names.
pub(super) fn gpu_display(proj4: &str) -> Option<GpuDisplay> {
    let rest = proj4.strip_prefix(PREFIX)?;
    let (lat, rest) = rest.split_once(" +lon_0=")?;
    let lon = rest.split_whitespace().next()?;
    Some(GpuDisplay::Orthographic {
        lon0: lon.parse().ok()?,
        lat0: lat.parse().ok()?,
    })
}

impl OctantApp {
    /// Draws heatmaps in Orthographic, centred on the data's lon/lat box when
    /// it is already reprojected (else on 0°, 0°), or on `centre` when given.
    pub(crate) fn choose_orthographic(&mut self, centre: Option<(f64, f64)>) {
        use super::DisplayProjection as D;
        let fresh = self.display_projection != D::Orthographic;
        // shortcut: lon/lat data drawn in lon/lat has no reprojection to read
        // its box from; it starts at 0°, 0° (whole-globe data, the usual case).
        let middle = (self.base_reprojection().filter(|_| fresh))
            .map(|r| (r.geo.lon[0] + r.geo.lon[1], r.geo.lat[0] + r.geo.lat[1]))
            .map(|(lon, lat)| (lon / 2.0, lat / 2.0));
        if let Some((lon, lat)) = centre.or(middle) {
            self.orthographic = OrthoCentre::new(lon, lat);
        }
        self.display_projection = D::Orthographic;
    }

    /// The share link's and action's name for the orthographic display with
    /// its centre: `orthographic,<lon>,<lat>`.
    pub(crate) fn orthographic_id(&self) -> String {
        let OrthoCentre { lon, lat, proj4: _ } = &self.orthographic;
        format!("orthographic,{lon:.3},{lat:.3}")
    }

    /// Turns the orthographic display by the heatmap's pan: the point under
    /// the canvas centre (in `plot_rect`, the quad on screen) becomes the
    /// centre and the pan goes back to zero. Whether it turned.
    pub(crate) fn recentre_orthographic(
        &mut self,
        canvas_rect: egui::Rect,
        plot_rect: egui::Rect,
        plot_type: PlotType,
    ) -> bool {
        let panned = self.nav.heatmap_pan != egui::Vec2::ZERO;
        let Some(r) = self.base_reprojection().filter(|_| panned) else {
            return false;
        };
        let ortho = matches!(r.mapping.gpu(), Some(GpuDisplay::Orthographic { .. }));
        if plot_type != PlotType::Heatmap || !ortho || plot_rect.width() <= 0.0 {
            return false;
        }
        let t = (canvas_rect.center() - plot_rect.min) / plot_rect.size();
        let (x, y) = r.box_point((t.x, t.y));
        let shrink = LIMB / x.hypot(y).max(LIMB);
        let Some((lon, lat)) = r.mapping.to_lon_lat(x * shrink, y * shrink) else {
            return false;
        };
        self.orthographic = OrthoCentre::new(lon, lat);
        self.nav.heatmap_pan = egui::Vec2::ZERO;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{OrthoCentre, gpu_display};
    use crate::plots::display_projection::GpuDisplay;

    #[test]
    fn a_centres_proj_string_names_its_gpu_display() {
        let c = OrthoCentre::new(190.0, 95.0);
        assert_eq!((c.lon, c.lat), (-170.0, 90.0));
        let gpu = gpu_display(&c.proj4);
        assert_eq!(
            gpu,
            Some(GpuDisplay::Orthographic {
                lon0: -170.0,
                lat0: 90.0
            })
        );
        let e = OrthoCentre::new(12.5, -33.25);
        let gpu = gpu_display(&e.proj4);
        assert_eq!(
            gpu,
            Some(GpuDisplay::Orthographic {
                lon0: 12.5,
                lat0: -33.25
            })
        );
        assert_eq!(gpu_display("+proj=ortho +lon_0=10"), None);
        assert_eq!(gpu_display("+proj=robin"), None);
    }
}
