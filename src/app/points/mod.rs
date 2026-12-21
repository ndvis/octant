//! Pipeline coordinator for `PlotType::Points`: plots a point store, decides which job its
//! batches need next (`next.rs`) and runs it (`spawn.rs`), applies the replies (`poll.rs`), and uploads
//! and paints them (`paint.rs`).

mod color;
mod next;
mod paint;
mod poll;
mod spawn;

use crate::app::layers::LayerId;
use crate::app::layers::points_state::PointsState;
use crate::app::{OctantApp, PointsPlotConfig};
use crate::data::StoreHandle;
use crate::data::points_job::{BatchRef, PointJob};
use crate::utils::colormap::registry;

impl OctantApp {
    /// Plots `handle`'s points on layer `id` when it is a point store (whether it is): point
    /// stores load batches through `sync_points_pipeline`, never as one 1D `OctantBlock`
    /// (which would stall the spinner and fall back to a line plot). The base layer plotting
    /// other data stops plotting points.
    pub(crate) fn plot_point_store(&mut self, id: LayerId, handle: Option<&StoreHandle>) -> bool {
        let Some(handle) = handle.filter(|h| h.as_point_source().is_some()) else {
            // Only point data draws as points: the new data starts as a heatmap. The points
            // stay drawn until its block arrives (`clear_points_layer`), so no landing flash.
            if id == LayerId::BASE && self.selected.plot_type == crate::plots::PlotType::Points {
                self.selected.plot_type = crate::plots::PlotType::Heatmap;
            }
            return false;
        };
        if let Some(layer) = self.layers.get_mut(id) {
            layer.load.block_key = None;
            layer.load.slice_request = None;
            layer.load.requested = None;
        }
        if id == LayerId::BASE {
            if let Some(gpu) = &self.wgpu_render_state
                && !crate::plots::PointsRenderer::supported(&gpu.adapter, &gpu.device)
            {
                let title = crate::i18n::tr(crate::i18n::DatasetKey::FormatLasShort);
                let detail = crate::i18n::tr(crate::i18n::NoticesKey::PointsGpuUnsupported);
                self.notify(crate::data::notice::Severity::Warning, title, detail);
                return true;
            }
            self.selected.plot_type = crate::plots::PlotType::Points;
            self.ui.layout.show_hero = false;
            // Points arrive as no block: the plotted state follows the selection now.
            self.sync_plotted_state_from_selected();
            self.init_points_layer_for_plot(handle.clone());
        } else {
            let title = crate::i18n::tr(crate::i18n::DatasetKey::FormatLasShort);
            let detail = crate::i18n::tr(crate::i18n::NoticesKey::PointsBaseLayerOnly);
            self.notify(crate::data::notice::Severity::Warning, title, detail);
        }
        true
    }

    /// Makes the base layer plot the points of `store` (the user clicked `Plot data`).
    fn init_points_layer_for_plot(&mut self, store: StoreHandle) {
        let plotted = self.layers.base.data.scattered.as_mut();
        if let Some(state) = plotted.filter(|s| s.store_uri() == store.source().uri) {
            // Plotting it again retries what failed.
            state.failed = None;
            return;
        }
        let saved_colormap = self.release_point_records();
        let attributes = self.point_attributes();
        let refinable = (self.effective_dataset_metadata()).is_some_and(|m| m.store_type == "COPC");
        // A colour or size attribute the new file lacks goes back to the default; one it has
        // stays (set by a share link before it plots, or kept from the last file).
        let cfg = &mut self.view.plot_configs.points;
        if !attributes.contains(&cfg.color_by) {
            cfg.color_by = PointsPlotConfig::DEFAULT_COLOR_BY.to_owned();
        }
        if cfg
            .size_by
            .as_ref()
            .is_some_and(|s| !attributes.contains(s))
        {
            cfg.size_by = None;
        }
        let mut state = PointsState::new(store, attributes, refinable);
        state.colormap_before_classes = saved_colormap;
        self.layers.base.data.scattered = Some(state);
        // Nothing gridded draws beside the points.
        self.layers.base.clear_2d();
        self.layers.base.clear_3d();
        self.layers.base.data.pyramid = None;
        self.layers.base.composite.enabled = false;
        self.layers.base.composite.channel_configs.clear();
        self.apply_point_variable_style(PointsPlotConfig::DEFAULT_COLOR_BY);
    }

    /// Stops plotting points once the base layer's other data arrived.
    pub(crate) fn clear_points_layer(&mut self) {
        if self.layers.base.data.scattered.is_none() {
            return;
        }
        let saved = self.release_point_records();
        // The colorbar's point attribute style goes with the points.
        let color = &mut self.layers.base.color;
        // Only a colormap Classification set goes back: one chosen since stays.
        if let Some(saved) = saved.as_deref().and_then(registry::find)
            && Some(color.colormap) == registry::find("classic:ASPRS classification")
        {
            color.colormap = saved;
        }
        color.custom_label = None;
        color.categorical = false;
    }

    /// Drops the plotted points, then lets their store drop the records it keeps (they no
    /// longer count against the cache budget; records batches still hold are never freed).
    /// The browser's worker drops them when the dataset closes. The colormap Classification
    /// replaced, if any.
    fn release_point_records(&mut self) -> Option<String> {
        self.layers.base.renderers.points = None;
        let mut state = self.layers.base.data.scattered.take()?;
        let (store, colormap) = (state.store.clone(), state.colormap_before_classes.take());
        drop(state);
        if let Some(src) = store.as_point_source()
            && !cfg!(target_arch = "wasm32")
        {
            src.set_cache_limit(0);
        }
        colormap
    }

    /// The attributes the plotted dataset's points carry.
    fn point_attributes(&self) -> Vec<String> {
        point_attributes_of(self.effective_dataset_metadata())
    }

    /// Drives the plotted points each frame: replies, the next job, GPU uploads.
    pub fn sync_points_pipeline(&mut self, ctx: &egui::Context) {
        self.share_cache_budget();
        if self.layers.base.data.scattered.is_none() {
            return;
        }
        self.forward_point_cache_limit();
        self.poll_point_replies();
        self.request_hovered_details(ctx);
        self.drop_point_sizes();
        if let Some((job, want)) = self.next_point_job(ctx) {
            let view = self.refine_view();
            if let (PointJob::Refine { .. }, Some(state)) =
                (&job, self.layers.base.data.scattered.as_mut())
            {
                state.last_refine_view = view;
            }
            self.spawn_point_job(ctx, job, Some(want));
        }
        self.upload_points_gpu();
    }

    /// Sizes the points uniformly again once "scale by" is cleared: nothing to load.
    fn drop_point_sizes(&mut self) {
        let cleared = self.view.plot_configs.points.size_by.is_none();
        let Some(state) = self.layers.base.data.scattered.as_mut() else {
            return;
        };
        let Some(loaded) = state
            .loaded
            .as_mut()
            .filter(|l| cleared && l.fields.size.is_some())
        else {
            return;
        };
        loaded.fields.size = None;
        for b in &mut state.batches {
            b.size = None;
        }
        state.pending_size_updates = Some(None);
    }

    /// Counts point records and the pyramid against the block cache's budget, so the cache
    /// size the user set holds everything together.
    fn share_cache_budget(&mut self) {
        let external = self.point_cache_bytes() + self.pyramid_bytes();
        self.data.block_cache.set_external_bytes(external);
    }

    /// Bytes of decoded point records kept for the plotted points.
    pub fn point_cache_bytes(&self) -> usize {
        let points = self.layers.base.data.scattered.as_ref();
        points.map_or(0, PointsState::cached_bytes)
    }

    pub fn pyramid_bytes(&self) -> usize {
        let pyramid = self.layers.base.data.pyramid.as_ref();
        pyramid.map_or(0, |p| p.bytes_size())
    }

    /// Point records get what blocks and the pyramid leave of the one cache budget.
    fn forward_point_cache_limit(&mut self) {
        let others = self.data.block_cache.current_bytes() + self.pyramid_bytes();
        let limit = self.data.block_cache.max_bytes().saturating_sub(others);
        let Some(state) = self.layers.base.data.scattered.as_mut() else {
            return;
        };
        if state.cache_limit == Some(limit) {
            return;
        }
        state.cache_limit = Some(limit);
        // The browser's worker takes the limit with its next job (`spawn.rs`).
        if let Some(src) = state.store.as_point_source()
            && !cfg!(target_arch = "wasm32")
        {
            src.set_cache_limit(limit);
            let bytes = src.cached_bytes();
            state
                .cache_bytes
                .store(bytes, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Reads every attribute of the point the GPU picked last, once per point.
    fn request_hovered_details(&mut self, ctx: &egui::Context) {
        let renderer = self.layers.base.renderers.points.as_ref();
        let Some((batch_id, point)) = renderer.and_then(|r| r.picked()?.hit) else {
            return;
        };
        let Some(state) = self.layers.base.data.scattered.as_mut() else {
            return;
        };
        let Ok(index) = usize::try_from(point) else {
            return;
        };
        if state
            .hover
            .as_ref()
            .is_some_and(|(key, _)| *key == (batch_id, index))
        {
            return;
        }
        let Some(batch) = state.batches.iter().find(|b| b.id == batch_id) else {
            return;
        };
        let batch = BatchRef::of(batch);
        state.hover = Some(((batch_id, index), None));
        self.spawn_point_job(ctx, PointJob::Details { batch, index }, None);
    }
}

/// The attributes a point dataset's points carry (its variable's `point_attributes`).
pub(crate) fn point_attributes_of(meta: Option<&crate::data::DatasetMetadata>) -> Vec<String> {
    let var = meta.and_then(|m| m.variables.first());
    let list = var.and_then(|v| v.attributes.get("point_attributes"));
    let names = list.map(|l| l.split(',').map(str::trim).filter(|s| !s.is_empty()));
    names.map_or_else(Vec::new, |n| n.map(str::to_owned).collect())
}
