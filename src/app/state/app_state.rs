//! Top-level application state struct definition.

use crate::app::layers::{LayerStack, VariableSelection};

#[derive(Default)]
pub struct OctantApp {
    /// Open datasets, block cache and prefetcher, coordinate and metadata loading.
    pub data: super::DataContext,
    /// The variable and dimensions staged in the UI (the Variables overlay
    /// and sliders); Plot copies it to the base layer.
    pub selected: VariableSelection,
    /// The plotted layers; the base layer is the plot on the canvas.
    pub layers: LayerStack,
    /// Camera, pan/zoom, plot settings and pyramid resampling.
    pub view: super::ViewState,
    /// Display projection, graticule and coastline overlay.
    pub geo: super::GeoDisplay,
    pub playback: super::PlaybackState,
    /// Figure export: settings, dialog, crop box and the capture in flight.
    pub export: super::ExportState,
    /// Panel layout, toasts, voice bar, colormap picking, variable tree caches.
    pub ui: super::UiState,
    /// Spoken or typed commands waiting their turn (`app::actions`).
    pub commands: crate::app::actions::CommandQueue,
    pub wgpu_render_state: Option<eframe::egui_wgpu::RenderState>,
    /// `--snapshot`: capturing the canvas once the plot settles.
    #[cfg(not(target_arch = "wasm32"))]
    pub snapshot: Option<crate::app::snapshot::Snapshot>,
}
