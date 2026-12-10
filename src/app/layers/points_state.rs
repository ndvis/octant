//! Per-layer state for scattered 3D point clouds (`PlotType::Points`).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender};

use crate::data::StoreHandle;
use crate::data::points::{
    BatchColumnUpdate, DENSITY_GRID_RES, PointBatch, PointRefinement, SceneTransform, count_density,
};
use crate::data::points_details::PointHoverDetails;
use crate::data::points_job::{Fields, PointReply};

/// What the loaded batches are for: their fields and point budget.
#[derive(Debug, Clone, PartialEq)]
pub struct PointsWant {
    pub fields: Fields,
    pub budget: usize,
}

impl PointsWant {
    /// Whether this is `color`, `size` and `budget`, compared without allocating.
    pub fn is(&self, color: &str, size: Option<&str>, budget: usize) -> bool {
        self.fields.color == color && self.fields.size.as_deref() == size && self.budget == budget
    }
}

/// The camera a refinement ran for: `(rot_x, rot_y, zoom, target)`.
pub type RefineView = (f32, f32, f32, [f32; 3]);

/// A hovered point, `(batch id, index)`, and its details once the source read them.
pub type HoveredPoint = ((u64, usize), Option<Box<PointHoverDetails>>);

/// CPU-side point batches, metadata, and async task state for one layer.
pub struct PointsState {
    /// The plotted store, kept so the plot loads and refines while other datasets are browsed.
    pub store: StoreHandle,
    /// The attributes points can be coloured and sized by (the file's `point_attributes`).
    pub attributes: Vec<String>,
    /// Whether views load more of the file (COPC); plain LAS/LAZ loads once.
    pub refinable: bool,
    /// What the loaded batches hold (`None` until the first batches arrive).
    pub loaded: Option<PointsWant>,
    /// What the load running now asks for.
    pub in_flight: Option<PointsWant>,
    /// A request that failed: not retried until the settings change.
    pub failed: Option<PointsWant>,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub total_points: u64,
    pub batches: Vec<PointBatch>,
    pub loaded_ids: BTreeSet<u64>,
    pub size_range: [f32; 2],
    /// Loaded points per cell over the x/y extent (`count_density`), for the cull's thinning.
    pub density: Vec<u32>,
    pub density_dirty: bool,
    pub gpu_needs_full_upload: bool,
    pub pending_color_updates: Option<Vec<BatchColumnUpdate>>,
    pub pending_size_updates: Option<Option<Vec<BatchColumnUpdate>>>,
    pub pending_delta: Option<PointRefinement>,
    pub is_loading: bool,
    /// Camera `(rot_x, rot_y, zoom, target)` when COPC refinement last ran.
    pub last_refine_view: Option<RefineView>,
    /// Bytes of decoded records the point source keeps (`PointBatchSource::cached_bytes`),
    /// updated as its jobs finish.
    pub cache_bytes: Arc<AtomicUsize>,
    /// The record cache limit last given to the source.
    pub cache_limit: Option<usize>,
    /// The hovered point's details: `(batch id, index)` and what the source answered.
    pub hover: Option<HoveredPoint>,
    /// The colormap colouring by Classification replaced, restored when the colour changes.
    pub colormap_before_classes: Option<String>,
    pub tx: Sender<PointReply>,
    pub rx: Receiver<PointReply>,
}

impl PointsState {
    pub fn new(store: StoreHandle, attributes: Vec<String>, refinable: bool) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self {
            store,
            attributes,
            refinable,
            loaded: None,
            in_flight: None,
            failed: None,
            bbox_min: [0.0; 3],
            bbox_max: [1.0; 3],
            total_points: 0,
            batches: Vec::new(),
            loaded_ids: BTreeSet::new(),
            size_range: [0.0, 1.0],
            density: vec![0; DENSITY_GRID_RES * DENSITY_GRID_RES],
            density_dirty: false,
            gpu_needs_full_upload: false,
            pending_color_updates: None,
            pending_size_updates: None,
            pending_delta: None,
            is_loading: false,
            last_refine_view: None,
            cache_bytes: Arc::default(),
            cache_limit: None,
            hover: None,
            colormap_before_classes: None,
            tx,
            rx,
        }
    }

    /// Bytes of decoded records the point source keeps.
    pub fn cached_bytes(&self) -> usize {
        self.cache_bytes.load(Ordering::Relaxed)
    }

    pub fn store_uri(&self) -> &str {
        &self.store.source().uri
    }

    /// Whether the first batches are still to come (none loaded and none failed).
    pub fn first_load_pending(&self) -> bool {
        self.loaded.is_none() && self.failed.is_none()
    }

    /// Lets the source drop the records no loaded batch holds (Flush All Caches); the cache
    /// limit comes back next frame (`forward_point_cache_limit`).
    pub fn flush_records(&mut self) {
        self.cache_limit = None;
        if let Some(src) = self.store.as_point_source()
            && !cfg!(target_arch = "wasm32")
        {
            src.set_cache_limit(0);
        }
    }

    /// Stops waiting for the running load (Abort): its reply goes to a dropped channel, and
    /// the settings it asked for wait until they change or are plotted again.
    pub fn abort_load(&mut self) {
        if !self.is_loading {
            return;
        }
        (self.tx, self.rx) = std::sync::mpsc::channel();
        self.is_loading = false;
        let in_flight = self.in_flight.take();
        // An aborted refine keeps the loaded settings (`last_refine_view` holds the view).
        if let Some(w) = in_flight.filter(|w| self.loaded.as_ref() != Some(w)) {
            self.failed = Some(w);
        }
        // A details read in flight answers on the old channel: ask again.
        self.hover = None;
    }

    /// The colour attribute the loaded batches hold.
    pub fn color_var(&self) -> Option<&str> {
        self.loaded.as_ref().map(|w| w.fields.color.as_str())
    }

    pub fn loaded_point_count(&self) -> usize {
        self.batches
            .iter()
            .map(PointBatch::point_count)
            .fold(0usize, usize::saturating_add)
    }

    /// Whether the file holds points not loaded yet (refinement may add some).
    pub fn needs_refinement(&self) -> bool {
        self.total_points > self.loaded_point_count() as u64
    }

    pub fn dataset_center(&self) -> [f64; 3] {
        [0, 1, 2].map(|i| 0.5 * (self.bbox_min[i] + self.bbox_max[i]))
    }

    pub fn dataset_extent(&self) -> [f32; 3] {
        [0, 1, 2].map(|i| (self.bbox_max[i] - self.bbox_min[i]).max(1e-6) as f32)
    }

    pub fn horizontal_scale(&self) -> f32 {
        let ext = self.dataset_extent();
        2.0 / ext[0].max(ext[1]).max(1e-6)
    }

    /// How the points sit in the scene at vertical exaggeration `v_exag`.
    pub fn scene(&self, v_exag: f32) -> SceneTransform {
        SceneTransform {
            center: self.dataset_center(),
            h_scale: self.horizontal_scale(),
            v_exag,
        }
    }

    /// Recounts the density grid from every loaded batch.
    pub fn recount_density(&mut self) {
        self.density.fill(0);
        let bbox = (self.bbox_min, self.bbox_max);
        for b in &self.batches {
            count_density(&mut self.density, b, bbox, false);
        }
        self.density_dirty = true;
    }

    /// Adds `batch` to the density grid, or takes it away with `remove`.
    pub fn count_batch(&mut self, batch: &PointBatch, remove: bool) {
        let bbox = (self.bbox_min, self.bbox_max);
        count_density(&mut self.density, batch, bbox, remove);
        self.density_dirty = true;
    }

    pub fn recompute_size_range(&mut self) {
        let total = self.loaded_point_count();
        let columns = self.batches.iter().filter_map(|b| b.size.as_deref());
        let range = crate::data::points::compute_percentile_range(columns, total, 0.02, 0.98);
        self.size_range = range.map_or([0.0, 1.0], |(lo, hi)| [lo, hi]);
    }
}
