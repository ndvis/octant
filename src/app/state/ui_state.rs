//! The app's chrome: panel layout, toasts, the voice bar, colormap picking
//! and the variable tree caches the panels draw from.

#[derive(Default)]
pub struct UiState {
    pub layout: super::UiLayoutState,
    /// Warnings, errors and results shown over the canvas.
    pub toasts: crate::ui::toast::Toasts,
    /// The voice bar and, while it listens, the microphone.
    pub voice: crate::ui::voice_bar::VoiceBar,
    /// The open dataset's variable tree, built once its metadata arrives.
    pub cached_variable_tree: Option<crate::data::VariableTreeGroup>,
    /// Filtered variable tree for `(selected.metadata_generation, query)`.
    pub cached_search: Option<crate::ui::variables_overlay::SearchCache>,
    pub preview_colormap: Option<u32>,
    pub colormaps: super::ColormapState,
}
