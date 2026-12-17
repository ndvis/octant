//! What 2D plots of georeferenced data are drawn in (`plans/PROJECTION_CHOICE_PLAN.md`):
//! the data's own CRS, lon/lat, a preset projection, or one typed in (`custom.rs`).
//! The sphere always places data through its CRS when known: the globe is its
//! own display.

use std::sync::{Arc, LazyLock};

/// What 2D plots are drawn in.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum DisplayProjection {
    /// The data's own grid and units: no reprojection (the default; the
    /// sphere still places projected data through its CRS).
    #[default]
    Native,
    /// Longitude and latitude, where the coastlines are.
    LonLat,
    EqualEarth,
    Robinson,
    Mollweide,
    /// The hemisphere around a centre the view's pan turns
    /// (`OctantApp::orthographic`, `ortho.rs`).
    Orthographic,
    /// A CRS typed in Settings or given by a share link, composed on the CPU.
    Custom(CustomDisplay),
}

/// A typed-in display: what was typed, and the proj string it resolved to.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomDisplay {
    pub input: Arc<str>,
    pub proj4: Arc<str>,
}

/// The presets' proj strings, made once so keys share them without allocating.
static PRESETS: LazyLock<[Arc<str>; 3]> = LazyLock::new(|| {
    [
        "+proj=eqearth +datum=WGS84 +units=m +no_defs".into(),
        "+proj=robin +datum=WGS84 +units=m +no_defs".into(),
        "+proj=moll +datum=WGS84 +units=m +no_defs".into(),
    ]
});

impl DisplayProjection {
    /// Every preset choice, in the order the Settings select lists them.
    pub const ALL: [Self; 6] = [
        Self::Native,
        Self::LonLat,
        Self::EqualEarth,
        Self::Robinson,
        Self::Mollweide,
        Self::Orthographic,
    ];

    /// Its name in share links (`proj=`) and actions: what was typed for a custom one.
    pub fn id(&self) -> &str {
        match self {
            Self::Native => "native",
            Self::LonLat => "lonlat",
            Self::EqualEarth => "equalearth",
            Self::Robinson => "robinson",
            Self::Mollweide => "mollweide",
            Self::Orthographic => "orthographic",
            Self::Custom(c) => &c.input,
        }
    }

    /// The proj string of a display other than the data's CRS and lon/lat;
    /// `None` too for Orthographic, whose centre the app holds (`OrthoCentre`).
    pub fn proj4(&self) -> Option<Arc<str>> {
        let preset = |i: usize| PRESETS.get(i).map(Arc::clone);
        match self {
            Self::Native | Self::LonLat | Self::Orthographic => None,
            Self::EqualEarth => preset(0),
            Self::Robinson => preset(1),
            Self::Mollweide => preset(2),
            Self::Custom(c) => Some(Arc::clone(&c.proj4)),
        }
    }

    /// The preset named `id` (any case); `None` for no known one.
    pub fn from_id(id: &str) -> Option<Self> {
        let id = id.trim();
        Self::ALL
            .into_iter()
            .find(|p| p.id().eq_ignore_ascii_case(id))
    }

    /// Whether a `plot_type` plot is drawn through its data's CRS: for projected
    /// data the sphere always and a heatmap unless the choice is the data's own
    /// CRS; for lon/lat data (`geographic`) a heatmap under another display only.
    pub fn reprojects(&self, plot_type: crate::plots::PlotType, geographic: bool) -> bool {
        use crate::plots::PlotType;
        match (plot_type, geographic) {
            (PlotType::Sphere, geographic) => !geographic,
            (_, false) => *self != Self::Native,
            (_, true) => !matches!(self, Self::Native | Self::LonLat),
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
