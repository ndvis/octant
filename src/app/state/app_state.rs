//! Top-level application state struct definition.

use crate::app::layers::{LayerStack, VariableSelection};

#[derive(Default)]
pub struct OctantApp {
    /// The variable and dimensions staged in the UI (the Variables overlay
    /// and sliders); Plot copies it to the base layer.
    pub selected: VariableSelection,
    pub cached_variable_tree: Option<crate::data::VariableTreeGroup>,
    /// Filtered variable tree for `(selected.metadata_generation, query)`.
    pub cached_search: Option<crate::ui::variables_overlay::SearchCache>,
    /// The plotted layers; the base layer is the plot on the canvas.
    pub layers: LayerStack,
    /// Open datasets, block cache and prefetcher, coordinate and metadata loading.
    pub data: super::DataContext,
    pub preview_colormap: Option<u32>,
    pub colormaps: super::ColormapState,
    pub nav: super::NavigationState,
    pub plot_configs: super::PlotConfigs,
    pub wgpu_render_state: Option<eframe::egui_wgpu::RenderState>,

    // Animation & Playback Controls
    pub playback: super::PlaybackState,

    pub layout: super::UiLayoutState,

    // 2D Flatmap Heatmap & 1D Line Plot Viewport Zoom / Pan State
    pub enable_pyramid_resampling: bool,
    pub pyramid_aggregation_op: crate::data::AggregationOp,

    /// Figure export: settings, dialog, crop box and the capture in flight.
    pub export: super::ExportState,
    /// Warnings, errors and results shown over the canvas.
    pub toasts: crate::ui::toast::Toasts,
    /// The voice bar and, while it listens, the microphone.
    pub voice: crate::ui::voice_bar::VoiceBar,
    /// Spoken or typed commands waiting their turn (`app::actions`).
    pub commands: crate::app::actions::CommandQueue,
    /// `--snapshot`: capturing the canvas once the plot settles.
    #[cfg(not(target_arch = "wasm32"))]
    pub snapshot: Option<crate::app::snapshot::Snapshot>,

    /// Display projection, graticule and coastline overlay.
    pub geo: super::GeoDisplay,
}
