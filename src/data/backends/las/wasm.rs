//! Browser data-worker LAS / LAZ / COPC store (`wasm32`).
//!
//! A data worker opens the file (`open`, from `data::worker::host`, reading it through
//! `backends::worker_reads`) and runs the page's point jobs on it (`data::worker::points`).
//! On the page the store only says it serves points.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use crate::data::blocks::{BlockStore, BlockStoreError};
use crate::data::octant_block::OctantBlock;
use crate::data::points::{
    BatchColorUpdate, BatchColumnUpdate, PointBatch, PointBatchSource, PointHoverDetails,
    PointRefinement, PointViewQuery,
};
use crate::data::points_job::{BatchRef, Fields};
use crate::data::slice_request::SliceRequest;
use crate::data::{CoordValues, DataSource, DatasetMetadata, VariableInfo};

use super::store::LasBlockStore;

thread_local! {
    static OPEN: RefCell<HashMap<String, Arc<LasBlockStore>>> = RefCell::default();
}

/// Handle to a worker-opened `LasBlockStore` on `wasm32`.
#[derive(Debug, Clone)]
pub struct WasmLasBlockStore {
    uri: String,
}

impl WasmLasBlockStore {
    pub fn open(uri: &str) -> Result<Self, BlockStoreError> {
        Ok(Self {
            uri: uri.trim_end_matches('/').to_owned(),
        })
    }

    fn with_store<R>(
        &self,
        f: impl FnOnce(&LasBlockStore) -> Result<R, BlockStoreError>,
    ) -> Result<R, BlockStoreError> {
        let store = OPEN.with_borrow(|o| o.get(&self.uri).cloned());
        match store {
            Some(s) => f(s.as_ref()),
            None => Err("LiDAR files are read by the data workers, which are not running".into()),
        }
    }
}

/// Opens `source` inside this data worker, once (`data::worker::host`).
pub async fn open(source: &DataSource) -> Result<(), String> {
    let uri = source.uri.trim_end_matches('/').to_owned();
    if OPEN.with_borrow(|o| o.contains_key(&uri)) {
        return Ok(());
    }
    let name = uri
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(&uri);
    let source = crate::data::backends::worker_reads::open(&uri).await?;
    let store = LasBlockStore::from_source(Arc::new(source), name).map_err(|e| {
        crate::data::backends::worker_reads::release(&uri);
        e.to_string()
    })?;
    OPEN.with_borrow_mut(|o| o.insert(uri, Arc::new(store)));
    Ok(())
}

/// Releases the worker-opened LAS store and local file handle for `uri`.
pub fn release(uri: &str) {
    let uri = uri.trim_end_matches('/');
    OPEN.with_borrow_mut(|o| o.remove(uri));
    crate::data::backends::worker_reads::release(uri);
}

impl BlockStore for WasmLasBlockStore {
    fn backend_name(&self) -> &str {
        "LAS"
    }

    fn variables(&self) -> Result<Vec<String>, BlockStoreError> {
        self.with_store(|s| s.variables())
    }

    fn inspect(&self) -> Result<DatasetMetadata, BlockStoreError> {
        self.with_store(|s| s.inspect())
    }

    fn variable_coordinates(
        &self,
        variable: &VariableInfo,
    ) -> Result<HashMap<String, CoordValues>, BlockStoreError> {
        self.with_store(|s| s.variable_coordinates(variable))
    }

    fn fetch_block(&self, request: &SliceRequest) -> Result<OctantBlock, BlockStoreError> {
        self.with_store(|s| s.fetch_block(request))
    }

    fn as_point_source(&self) -> Option<&dyn PointBatchSource> {
        Some(self)
    }
}

impl PointBatchSource for WasmLasBlockStore {
    fn point_bounds(&self) -> ([f64; 3], [f64; 3]) {
        OPEN.with_borrow(|o| {
            o.get(&self.uri)
                .map(|s| s.point_bounds())
                .unwrap_or(([0.0; 3], [1.0; 3]))
        })
    }

    fn total_points(&self) -> u64 {
        OPEN.with_borrow(|o| o.get(&self.uri).map_or(0, |s| s.total_points()))
    }

    fn set_cache_limit(&self, bytes: usize) {
        OPEN.with_borrow(|o| o.get(&self.uri).map(|s| s.set_cache_limit(bytes)));
    }

    fn cached_bytes(&self) -> usize {
        OPEN.with_borrow(|o| o.get(&self.uri).map_or(0, |s| s.cached_bytes()))
    }

    fn load_initial_batches(
        &self,
        color_var: &str,
        size_var: Option<&str>,
        budget: usize,
    ) -> Result<Vec<PointBatch>, BlockStoreError> {
        self.with_store(|s| s.load_initial_batches(color_var, size_var, budget))
    }

    fn reload_color(
        &self,
        batches: &[BatchRef],
        color_var: &str,
    ) -> Result<Vec<BatchColorUpdate>, BlockStoreError> {
        self.with_store(|s| s.reload_color(batches, color_var))
    }

    fn reload_size(
        &self,
        batches: &[BatchRef],
        size_var: &str,
    ) -> Result<Vec<BatchColumnUpdate>, BlockStoreError> {
        self.with_store(|s| s.reload_size(batches, size_var))
    }

    fn refine_for_view(
        &self,
        loaded_ids: &BTreeSet<u64>,
        view: &PointViewQuery,
        budget: usize,
        fields: &Fields,
    ) -> Result<PointRefinement, BlockStoreError> {
        self.with_store(|s| s.refine_for_view(loaded_ids, view, budget, fields))
    }

    fn inspect_point(
        &self,
        batch: &BatchRef,
        local_idx: usize,
    ) -> Result<PointHoverDetails, BlockStoreError> {
        self.with_store(|s| s.inspect_point(batch, local_idx))
    }
}
