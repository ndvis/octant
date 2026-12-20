//! The orthographic display: the hemisphere around a centre, drawn by
//! `display.wgsl`. Panning turns it by the angles the pan spans and the pan
//! goes back to zero, so dragging spins the globe; the table is kept and only
//! the quad's display changes (`with_display`, `switch_base_display`).

use std::borrow::Cow;
use std::sync::Arc;

use crate::app::OctantApp;
use crate::plots::PlotType;
use crate::plots::display_projection::GpuDisplay;

/// What starts the proj string of an orthographic centre (`OrthoCentre::proj4`).
const PREFIX: &str = "+proj=ortho +lat_0=";
/// What ends it: a typed-in `+proj=ortho` with other parameters is not ours.
const SUFFIX: &str = " +R=6378137 +units=m +no_defs";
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
        let proj4 = format!("{PREFIX}{lat} +lon_0={lon}{SUFFIX}");
        Self {
            lon,
            lat,
            proj4: proj4.into(),
        }
    }
}

/// The centre in `orthographic,<lon>,<lat>` (`OctantApp::display_id`).
pub(crate) fn centre_of(id: &str) -> Option<(f64, f64)> {
    let (name, centre) = id.trim().split_once(',')?;
    let (lon, lat) = centre.split_once(',')?;
    let number = |s: &str| s.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    let named = name.eq_ignore_ascii_case("orthographic");
    named.then(|| Some((number(lon)?, number(lat)?))).flatten()
}

/// The GPU display an orthographic centre's proj string names (exactly
/// `OrthoCentre::new`'s form, finite numbers).
pub(super) fn gpu_display(proj4: &str) -> Option<GpuDisplay> {
    let rest = proj4.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
    let (lat, lon) = rest.split_once(" +lon_0=")?;
    let number = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite());
    Some(GpuDisplay::Orthographic {
        lon0: number(lon)?,
        lat0: number(lat)?,
    })
}

impl OctantApp {
    /// Draws heatmaps in Orthographic, centred on the data's lon/lat box when
    /// it is already reprojected (else on 0°, 0°), or on `centre` when given.
    pub(crate) fn choose_orthographic(&mut self, centre: Option<(f64, f64)>) {
        use super::DisplayProjection as D;
        let fresh = self.geo.display_projection != D::Orthographic;
        // shortcut: lon/lat data drawn in lon/lat has no reprojection to read
        // its box from; it starts at 0°, 0° (whole-globe data, the usual case).
        let middle = (self.base_reprojection().filter(|_| fresh))
            .map(|r| (r.geo.lon[0] + r.geo.lon[1], r.geo.lat[0] + r.geo.lat[1]))
            .map(|(lon, lat)| (lon / 2.0, lat / 2.0));
        if let Some((lon, lat)) = centre.or(middle) {
            self.geo.orthographic = OrthoCentre::new(lon, lat);
        } else if fresh {
            self.geo.orthographic = OrthoCentre::default();
        }
        // A pan left from another display would turn the globe off this centre.
        self.view.nav.heatmap_pan = egui::Vec2::ZERO;
        self.geo.display_projection = D::Orthographic;
    }

    /// Turns the orthographic display by the heatmap's pan: by the angles
    /// (asin of the display x/y) from the centre to the point under the
    /// canvas centre (in `plot_rect`, the quad on screen), and the pan goes
    /// back to zero; it stops at a pole rather than crossing it (the north-up
    /// globe would flip). Whether it turned.
    pub(crate) fn recentre_orthographic(
        &mut self,
        canvas_rect: egui::Rect,
        plot_rect: egui::Rect,
        plot_type: PlotType,
    ) -> bool {
        let panned = self.view.nav.heatmap_pan != egui::Vec2::ZERO;
        // A typed-in `+proj=ortho` is drawn on the GPU too, but not turned.
        let chosen = self.geo.display_projection == super::DisplayProjection::Orthographic;
        let Some(r) = self.base_reprojection().filter(|_| panned && chosen) else {
            return false;
        };
        let Some(GpuDisplay::Orthographic { lon0, lat0 }) = r.mapping.gpu() else {
            return false;
        };
        let sized = plot_rect.width() > 0.0 && plot_rect.height() > 0.0;
        if plot_type != PlotType::Heatmap || !sized {
            return false;
        }
        let t = (canvas_rect.center() - plot_rect.min) / plot_rect.size();
        let (x, y) = r.box_point((t.x, t.y));
        let shrink = LIMB / x.hypot(y).max(LIMB);
        // By angles, not onto the point under the centre, whose longitude races
        // near a pole: as fast at any latitude, latitude stopping at ±90°.
        let lon = lon0 + (x * shrink).asin().to_degrees();
        let lat = lat0 + (y * shrink).asin().to_degrees();
        self.geo.orthographic = OrthoCentre::new(lon, lat);
        self.view.nav.heatmap_pan = egui::Vec2::ZERO;
        true
    }
}

impl crate::app::state::GeoDisplay {
    /// The share link's name for the display: `orthographic,<lon>,<lat>` with
    /// the orthographic centre, else the choice's id.
    pub(crate) fn display_id(&self) -> Cow<'_, str> {
        if self.display_projection != super::DisplayProjection::Orthographic {
            return Cow::Borrowed(self.display_projection.id());
        }
        let OrthoCentre { lon, lat, proj4: _ } = &self.orthographic;
        Cow::Owned(format!("orthographic,{lon:.3},{lat:.3}"))
    }

    /// The display's proj string: the orthographic centre's, else the choice's.
    pub(crate) fn display_proj4(&self) -> Option<Arc<str>> {
        match &self.display_projection {
            super::DisplayProjection::Orthographic => Some(Arc::clone(&self.orthographic.proj4)),
            other => other.proj4(),
        }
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
        let typed = "+proj=ortho +lat_0=40 +lon_0=-100 +x_0=500000 +R=6378137 +units=m +no_defs";
        assert_eq!(gpu_display(typed), None);
        let nan = "+proj=ortho +lat_0=NaN +lon_0=0 +R=6378137 +units=m +no_defs";
        assert_eq!(gpu_display(nan), None);
    }
}
