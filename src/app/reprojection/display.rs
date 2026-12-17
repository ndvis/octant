//! What 2D plots of georeferenced data are drawn in (`plans/PROJECTION_CHOICE_PLAN.md`):
//! the data's own CRS, or lon/lat. The sphere always places data through its
//! CRS when known: the globe is its own display.

/// What 2D plots are drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayProjection {
    /// The data's own grid and units: no reprojection.
    Native,
    /// Longitude and latitude, where the coastlines are.
    #[default]
    LonLat,
}

impl DisplayProjection {
    /// Every choice, in the order the Settings select lists them.
    pub const ALL: [Self; 2] = [Self::Native, Self::LonLat];

    /// Its name in share links (`proj=`) and actions.
    pub fn id(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::LonLat => "lonlat",
        }
    }

    /// The choice named `id` (any case); `None` for no known one.
    pub fn from_id(id: &str) -> Option<Self> {
        let id = id.trim();
        Self::ALL
            .into_iter()
            .find(|p| p.id().eq_ignore_ascii_case(id))
    }

    /// Whether a `plot_type` plot of projected data is drawn through its CRS:
    /// the sphere always, a heatmap unless the choice is the data's own CRS.
    pub fn reprojects(self, plot_type: crate::plots::PlotType) -> bool {
        plot_type == crate::plots::PlotType::Sphere || self != Self::Native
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
        assert_eq!(D::from_id("robinson"), None);
    }

    #[test]
    fn the_sphere_reprojects_whatever_the_choice() {
        assert!(D::Native.reprojects(PlotType::Sphere));
        assert!(D::LonLat.reprojects(PlotType::Sphere));
        assert!(D::LonLat.reprojects(PlotType::Heatmap));
        assert!(!D::Native.reprojects(PlotType::Heatmap));
    }
}
