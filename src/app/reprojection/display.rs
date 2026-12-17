//! What 2D plots of georeferenced data are drawn in (`plans/PROJECTION_CHOICE_PLAN.md`):
//! the data's own CRS, lon/lat, or a preset projection. The sphere always
//! places data through its CRS when known: the globe is its own display.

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
    pub fn reprojects(self, plot_type: crate::plots::PlotType, geographic: bool) -> bool {
        use crate::plots::PlotType;
        match (plot_type, geographic) {
            (PlotType::Sphere, geographic) => !geographic,
            (_, false) => self != Self::Native,
            (_, true) => self.proj4().is_some(),
        }
    }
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
