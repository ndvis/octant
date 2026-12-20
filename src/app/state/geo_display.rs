//! How geographic plots are displayed: the projection they are drawn in, the
//! graticule, and the coastline overlay with its renderers and downloads.

use std::sync::Arc;

use crate::plots::{Coastline3DRenderer, CoastlineRenderer};

pub struct GeoDisplay {
    /// Whether to render the coastline overlay on geographic plot types.
    pub show_coastlines: bool,
    /// What 2D plots of projected data are drawn in (`app::reprojection`).
    pub display_projection: crate::app::reprojection::DisplayProjection,
    /// The Projection setting's typed-in CRS field.
    pub projection_input: crate::app::reprojection::ProjectionInput,
    /// The orthographic display's centre, turned by the heatmap's pan.
    pub orthographic: crate::app::reprojection::OrthoCentre,
    /// RGBA line color for coastlines [0..1]. Theme-aware default applied at
    /// render time if this is `None`; set to `Some` when the user picks a color.
    pub coastline_color: Option<[f32; 4]>,
    /// GPU renderer — initialised lazily on first pipeline build.
    pub coastline_renderer: Option<Arc<CoastlineRenderer>>,
    /// The 2D coastlines' display (`app::reprojection::coast`).
    pub coastline_2d: crate::app::reprojection::DisplayCoastlines,
    /// The graticule over a heatmap in a display (`app::reprojection::graticule`).
    pub graticule: crate::app::reprojection::Graticule,
    /// GPU renderer for coastlines projected onto 3D surfaces and spheres.
    pub coastline_3d_renderer: Option<Arc<Coastline3DRenderer>>,
    /// Current LOD loaded in the GPU buffer.
    pub coastline_current_lod: crate::plots::CoastlineLod,
    /// In-flight coastline LOD download and its receiver.
    pub coastline_rx: Option<(crate::plots::CoastlineLod, crate::plots::CoastlineReceiver)>,
    /// Whether a higher LOD coastline is currently downloading.
    pub coastline_is_loading: bool,
    /// Whether to clip coastlines strictly to the spatial boundary of the active dataset.
    pub coastline_crop_to_data_domain: bool,
    /// Line width for coastline rendering (1.0 to 4.0).
    pub coastline_line_width: f32,
}

impl Default for GeoDisplay {
    fn default() -> Self {
        Self {
            show_coastlines: false,
            display_projection: Default::default(),
            projection_input: Default::default(),
            orthographic: Default::default(),
            coastline_color: None,
            coastline_renderer: None,
            coastline_2d: Default::default(),
            graticule: Default::default(),
            coastline_3d_renderer: None,
            coastline_current_lod: crate::plots::CoastlineLod::Lod110m,
            coastline_rx: None,
            coastline_is_loading: false,
            coastline_crop_to_data_domain: true,
            coastline_line_width: 1.0,
        }
    }
}
