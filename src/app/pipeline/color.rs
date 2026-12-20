//! Color parameter resolution and bounds resetting for visualization shaders.

use crate::app::OctantApp;
use crate::app::layers::Layer;
use crate::plots::common::PlotColorParams;

impl OctantApp {
    /// Resets global and local colormap normalization limits.
    pub fn reset_variable_bounds(&mut self) {
        self.layers.base.color.reset_bounds();
    }

    /// Whether `PlotType::Points` is rendering direct packed RGBA (`RGB`, `RGBA (Intensity)`,
    /// `Red`, `Green`, or `Blue`), which bypasses and hides the colormap and colorbar.
    pub fn is_points_direct_color(&self, layer: &Layer) -> bool {
        if layer.id() != crate::app::layers::LayerId::BASE
            || self.effective_canvas_plot_type() != crate::plots::PlotType::Points
        {
            return false;
        }
        let active_var = (layer.data.scattered.as_ref())
            .and_then(|s| s.color_var())
            .unwrap_or(self.view.plot_configs.points.color_by.as_str());
        is_direct_point_color_var(active_var)
    }

    /// Assembles the complete `PlotColorParams` uniform bundle for `layer`.
    pub fn get_color_params(&self, layer: &Layer) -> PlotColorParams {
        layer.color.params(
            self.layer_colormap(layer),
            layer.composite.enabled || self.is_points_direct_color(layer),
            self.effective_canvas_plot_type().draws_categories(),
            layer.data.matrix.as_ref(),
        )
    }
}

/// Whether `var_name` encodes direct packed RGBA values (bypassing the colormap & colorbar).
pub fn is_direct_point_color_var(var_name: &str) -> bool {
    matches!(
        var_name,
        "RGB" | "RGBA (Intensity)" | "Red" | "Green" | "Blue"
    )
}
