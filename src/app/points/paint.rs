//! Uploads the base layer's point batches to the GPU and paints them (`PointsCallback`).

use std::sync::Arc;

use crate::app::OctantApp;
use crate::app::layers::Layer;
use crate::plots::{PlotType, PointsCallback, PointsRenderer, PointsUniformParams};

use crate::app::pipeline::paint_layer::CanvasView;

/// Colours drawn with the point's intensity as its opacity.
const TRANSLUCENT_POINT_COLOR: &str = "RGBA (Intensity)";

impl OctantApp {
    /// Sends the GPU what changed of the batches since the last frame.
    pub(super) fn upload_points_gpu(&mut self) {
        let Some(gpu) = &self.wgpu_render_state else {
            return;
        };
        let Some(state) = self.layers.base.data.scattered.as_mut() else {
            return;
        };
        if state.batches.is_empty() {
            // Nothing loaded: drop what an earlier load left drawn.
            let renderer = self.layers.base.renderers.points.as_ref();
            if let Some(renderer) = renderer.filter(|r| r.has_batches()) {
                renderer.set_batches(&gpu.device, &[]);
            }
            return;
        }
        if self.layers.base.renderers.points.is_none()
            && !PointsRenderer::supported(&gpu.adapter, &gpu.device)
        {
            return;
        }
        let renderer =
            self.layers.base.renderers.points.get_or_insert_with(|| {
                Arc::new(PointsRenderer::new(&gpu.device, gpu.target_format))
            });
        if state.density_dirty {
            renderer.set_density(&gpu.queue, &state.density);
            state.density_dirty = false;
        }
        if state.gpu_needs_full_upload {
            renderer.set_batches(&gpu.device, &state.batches);
            state.gpu_needs_full_upload = false;
            state.pending_color_updates = None;
            state.pending_size_updates = None;
            state.pending_delta = None;
            return;
        }
        if let Some(delta) = state.pending_delta.take() {
            renderer.apply_delta(&gpu.device, &delta.added, &delta.evicted_ids);
        }
        if let Some(color_updates) = state.pending_color_updates.take() {
            renderer.update_colors(&gpu.queue, &color_updates);
        }
        if let Some(size_updates) = state.pending_size_updates.take() {
            renderer.update_sizes(&gpu.device, &gpu.queue, size_updates.as_deref());
        }
    }

    /// Paints `PlotType::Points` via `PointsCallback`.
    pub(crate) fn paint_points(&self, ui: &egui::Ui, layer: &Layer, view: &CanvasView) {
        let (Some(renderer), Some(state)) = (&layer.renderers.points, &layer.data.scattered) else {
            return;
        };
        let aspect = crate::plots::common::compute_aspect_ratio(&view.plot_rect);
        let cfg = &self.view.plot_configs.points;
        let ppp = ui.ctx().pixels_per_point();
        let params = PointsUniformParams {
            color: self.get_color_params(layer),
            camera: self
                .view
                .nav
                .orbit_camera(PlotType::Points, aspect)
                .uniform(),
            slice: self.view.plot_configs.slice.uniform_in([false; 3], None),
            scene: state.scene(cfg.vertical_exaggeration),
            dataset_extent: state.dataset_extent(),
            point_size: cfg.point_size * ppp,
            has_size_attr: state
                .loaded
                .as_ref()
                .is_some_and(|l| l.fields.size.is_some()),
            size_range: state.size_range,
            size_factor_range: [cfg.size_min_factor, cfg.size_max_factor],
            viewport_px: [view.plot_rect.width() * ppp, view.plot_rect.height() * ppp],
            // One point per logical pixel where they pile up (the viewport is physical).
            points_per_pixel: 1.0 / (ppp * ppp),
        };
        let transparency = if state.color_var() == Some(TRANSLUCENT_POINT_COLOR) {
            self.translucent()
        } else {
            self.transparency_mode(layer)
        };
        let callback = eframe::egui_wgpu::Callback::new_paint_callback(
            view.plot_rect,
            PointsCallback {
                renderer: renderer.clone(),
                params,
                rect: view.plot_rect,
                transparency,
            },
        );
        ui.painter().add(callback);
    }
}
