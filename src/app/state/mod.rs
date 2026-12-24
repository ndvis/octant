//! Top-level application state, dimension configurations, and session management.

pub mod active_dataset;
pub mod alpha_state;
pub mod app_state;
pub mod camera_motion;
#[cfg(test)]
mod camera_motion_tests;
mod camera_tween;
pub mod colormap_state;
pub mod data_context;
pub mod dataset_activation;
#[cfg(test)]
mod dataset_activation_tests;
mod dataset_release;
pub mod dimension_defaults;
pub mod dimension_state;
pub mod export_state;
pub mod geo_display;
pub mod line_profile;
#[cfg(test)]
mod line_profile_tests;
pub mod line_series;
pub mod navigation;
mod notifications;
pub mod plate;
pub mod playback;
pub mod plot_configs;
pub mod plot_type;
#[cfg(test)]
mod plot_type_tests;
mod points_config;
mod rgb_raster;
#[cfg(test)]
mod rgb_raster_tests;
pub mod session;
pub mod slicer;
#[cfg(test)]
mod slicer_tests;
pub mod ui_layout;
pub mod ui_state;
pub mod view_state;

pub use app_state::OctantApp;
pub use colormap_state::ColormapState;
pub use data_context::DataContext;
pub use dimension_state::{AnimationRole, DimConfig, SpatialRole};
pub use export_state::ExportState;
pub use geo_display::GeoDisplay;
pub use navigation::NavigationState;
pub use octant_data::{Format, ProceduralKind};
pub use playback::PlaybackState;
pub use plot_configs::{MeshDetail, PlotConfigs, VolumeSurface};
pub use slicer::{SliceAxis, SliceMode, Slicer};
pub use ui_layout::UiLayoutState;
pub use ui_state::UiState;
pub use view_state::ViewState;
