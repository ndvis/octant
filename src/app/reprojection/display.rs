//! What 2D plots of georeferenced data are drawn in (`plans/PROJECTION_CHOICE_PLAN.md`):
//! the data's own CRS, lon/lat, or a preset projection. The sphere always
//! places data through its CRS when known: the globe is its own display.

use std::sync::Arc;

use super::DataEdges;
use crate::app::OctantApp;
use crate::app::layers::LayerId;
use crate::data::coordinates::naming::{is_lat_name, is_lon_name};
use crate::data::crs::{Resolution, resolve};
use crate::plots::PlotType;

/// What 2D plots are drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayProjection {
    /// The data's own grid and units: no reprojection.
    Native,
    /// Longitude and latitude, where the coastlines are.
    #[default]
    LonLat,
    EqualEarth,
    Robinson,
    Mollweide,
}

impl DisplayProjection {
    /// Every choice, in the order the Settings select lists them.
    pub const ALL: [Self; 5] = [
        Self::Native,
        Self::LonLat,
        Self::EqualEarth,
        Self::Robinson,
        Self::Mollweide,
    ];

    /// Its name in share links (`proj=`) and actions.
    pub fn id(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::LonLat => "lonlat",
            Self::EqualEarth => "equalearth",
            Self::Robinson => "robinson",
            Self::Mollweide => "mollweide",
        }
    }

    /// The proj string of a display other than the data's CRS and lon/lat.
    pub fn proj4(self) -> Option<&'static str> {
        match self {
            Self::Native | Self::LonLat => None,
            Self::EqualEarth => Some("+proj=eqearth +datum=WGS84 +units=m +no_defs"),
            Self::Robinson => Some("+proj=robin +datum=WGS84 +units=m +no_defs"),
            Self::Mollweide => Some("+proj=moll +datum=WGS84 +units=m +no_defs"),
        }
    }

    /// The choice named `id` (any case); `None` for no known one.
    pub fn from_id(id: &str) -> Option<Self> {
        let id = id.trim();
        Self::ALL
            .into_iter()
            .find(|p| p.id().eq_ignore_ascii_case(id))
    }

    /// Whether a `plot_type` plot is drawn through its data's CRS: for projected
    /// data the sphere always and a heatmap unless the choice is the data's own
    /// CRS; for lon/lat data (`geographic`) a heatmap under a preset only.
    pub fn reprojects(self, plot_type: PlotType, geographic: bool) -> bool {
        match (plot_type, geographic) {
            (PlotType::Sphere, geographic) => !geographic,
            (_, false) => self != Self::Native,
            (_, true) => self.proj4().is_some(),
        }
    }
}

/// Lon/lat of data without a CRS.
pub(super) const WGS84_PROJ4: &str = "+proj=longlat +datum=WGS84 +no_defs";
/// [`WGS84_PROJ4`], one copy cloned each frame.
static WGS84: std::sync::LazyLock<Arc<str>> = std::sync::LazyLock::new(|| Arc::from(WGS84_PROJ4));

impl OctantApp {
    /// Whether the Projection choice changes a `plot_type` plot (Settings, links).
    pub(crate) fn projection_offered(&self, plot_type: PlotType) -> bool {
        plot_type == PlotType::Heatmap && self.display_source(plot_type).is_some()
    }

    /// The base layer's proj string and whether it is lon/lat, when a
    /// `plot_type` plot could be drawn through it: a projected CRS (heatmap or
    /// sphere), or lon/lat data (named so, or with a geographic CRS) under a
    /// heatmap. Then the Projection choice applies.
    pub(crate) fn display_source(&self, plot_type: PlotType) -> Option<(Arc<str>, bool)> {
        if let Some(crs) = self.projected_crs(plot_type) {
            return Some((Arc::clone(&crs.proj4), false));
        }
        // shortcut: overlays keep the plain quad (`mod.rs`), so lon/lat data with
        // one drawn stays in lon/lat; offer presets with them once overlays follow.
        let overlaid = self.layers.overlays().iter().any(|l| l.is_drawn());
        let lon_lat = plot_type == PlotType::Heatmap && self.plot_is_geographic();
        if !lon_lat || overlaid || !self.drawable_grid() {
            return None;
        }
        match self
            .layer_variable_info(LayerId::BASE)?
            .crs
            .as_ref()
            .map(resolve)
        {
            Some(Resolution::Ready(crs)) => Some((Arc::clone(&crs.proj4), true)),
            _ => self.lon_lat_dims().then(|| (Arc::clone(&WGS84), true)),
        }
    }

    /// The base layer's CRS when it resolves as projected and a `plot_type` plot
    /// can be drawn in lon/lat (one-level regular heatmap or sphere): then reprojection is offered.
    fn projected_crs(&self, plot_type: PlotType) -> Option<Arc<crate::data::crs::Crs>> {
        let drawable = matches!(plot_type, PlotType::Heatmap | PlotType::Sphere);
        if !drawable || !self.drawable_grid() {
            return None;
        }
        let crs = self.layer_variable_info(LayerId::BASE)?.crs.as_ref()?;
        match resolve(crs) {
            Resolution::Ready(crs) if !crs.geographic => Some(crs),
            _ => None,
        }
    }

    /// Whether the base layer's grid can go through a table: one level (no
    /// `MatrixPyramid`, not OME) on a regular grid.
    fn drawable_grid(&self) -> bool {
        let base = &self.layers.base;
        let one_level = base.data.pyramid.is_none() && !self.is_ome_dataset();
        let regular = (base.data.matrix.as_ref()).is_some_and(|m| m.grid.render_coord_mode() <= 1);
        one_level && regular
    }

    /// Whether the plotted x and y dimensions are named as longitude and
    /// latitude (not a bare `x`/`y`, which plain arrays use too).
    fn lon_lat_dims(&self) -> bool {
        let Some(var) = self.layer_variable_info(LayerId::BASE) else {
            return false;
        };
        let named = |axis: usize, is: fn(&str) -> bool| {
            let name = var.dimension_names.get(self.get_spatial_dim_index(axis));
            name.is_some_and(|n| is(n) && !n.trim().eq_ignore_ascii_case(["x", "y"][axis]))
        };
        named(0, is_lon_name) && named(1, is_lat_name)
    }
}

/// Whether `edges` can be longitudes and latitudes in degrees: half a cell of up
/// to 5° past the globe allowed (2.5° reanalyses reach ±91.25).
pub(super) fn in_degrees(e: DataEdges) -> bool {
    e.left >= -182.5
        && e.right <= 362.5
        && e.right - e.left <= 365.0
        && e.bottom >= -92.5
        && e.top <= 92.5
}

#[cfg(test)]
mod tests {
    use super::DisplayProjection as D;
    use crate::plots::PlotType;

    #[test]
    fn ids_round_trip_in_any_case() {
        for p in D::ALL {
            assert_eq!(D::from_id(p.id()), Some(p));
        }
        assert_eq!(D::from_id(" LonLat "), Some(D::LonLat));
        assert_eq!(D::from_id("Robinson"), Some(D::Robinson));
        assert_eq!(D::from_id("winkel"), None);
    }

    #[test]
    fn the_sphere_reprojects_projected_data_whatever_the_choice() {
        assert!(D::Native.reprojects(PlotType::Sphere, false));
        assert!(D::LonLat.reprojects(PlotType::Sphere, false));
        assert!(!D::Robinson.reprojects(PlotType::Sphere, true));
        assert!(D::LonLat.reprojects(PlotType::Heatmap, false));
        assert!(!D::Native.reprojects(PlotType::Heatmap, false));
    }

    #[test]
    fn lon_lat_data_is_reprojected_under_presets_only() {
        assert!(!D::Native.reprojects(PlotType::Heatmap, true));
        assert!(!D::LonLat.reprojects(PlotType::Heatmap, true));
        assert!(D::EqualEarth.reprojects(PlotType::Heatmap, true));
        assert!(D::Mollweide.reprojects(PlotType::Heatmap, true));
    }
}
