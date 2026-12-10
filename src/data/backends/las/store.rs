//! `LasBlockStore`: `BlockStore` implementation for `.las`, `.laz`, and `.copc.laz`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use crate::data::backends::netcdf::pure::read_ahead::RangeSource;
use crate::data::blocks::{BlockStore, BlockStoreError};
use crate::data::octant_block::OctantBlock;
use crate::data::slice_request::SliceRequest;
use crate::data::{CoordValues, DatasetMetadata, VariableInfo};

use super::attributes::available_attributes;
use super::chunks::{ChunkSpan, read_laz_chunk_table};
use super::copc::CopcHierarchy;
use super::header::LasHeaderInfo;
use super::record_cache::RecordCache;

/// BlockStore backed by a LAS, LAZ, or COPC file over any `RangeSource`.
pub struct LasBlockStore {
    source: Arc<dyn RangeSource + Send + Sync>,
    header: LasHeaderInfo,
    metadata: DatasetMetadata,
    /// Lazily loaded LAZ chunk table (for non-COPC files).
    chunks: RwLock<Option<Arc<[ChunkSpan]>>>,
    /// Lazily expanded COPC hierarchy (for COPC files).
    copc_hierarchy: RwLock<Option<Arc<CopcHierarchy>>>,
    /// Decompressed records of the chunks used lately (`records.rs`).
    record_cache: Mutex<RecordCache>,
    /// The record cache's bytes, read without its lock.
    record_bytes: Arc<AtomicUsize>,
    /// The GPS time every column's times are less (`gps_origin`), found once.
    gps_origin: OnceLock<Option<f64>>,
    /// The file's colour scale (`color_scale`), sampled once.
    color_scale: OnceLock<super::color::ColorScale>,
}

impl LasBlockStore {
    /// Opens a LAS/LAZ/COPC file from any `RangeSource`: header, VLRs, chunk table and a few
    /// sample chunks to tell which attributes the file fills.
    pub fn from_source(
        source: Arc<dyn RangeSource + Send + Sync>,
        name: &str,
    ) -> Result<Self, BlockStoreError> {
        let header = LasHeaderInfo::read_from_source(source.as_ref())
            .map_err(|e| -> BlockStoreError { e.into() })?;
        let copc_hierarchy = match &header.copc_info {
            Some(info) => Some(Arc::new(
                CopcHierarchy::read_root(source.as_ref(), info)
                    .map_err(|e| -> BlockStoreError { e.into() })?,
            )),
            None => None,
        };
        let all = available_attributes(header.point_format, &header.extra_dims);
        let metadata = header.to_dataset_metadata(name, &all);
        let record_cache = RecordCache::default();
        let mut store = Self {
            source,
            header,
            metadata,
            chunks: RwLock::new(None),
            copc_hierarchy: RwLock::new(copc_hierarchy),
            record_bytes: record_cache.bytes_handle(),
            gps_origin: OnceLock::new(),
            color_scale: OnceLock::new(),
            record_cache: Mutex::new(record_cache),
        };
        // A file whose chunks cannot be sampled still opens with every attribute its format has.
        match super::presence::present_attributes(&store) {
            Ok(attrs) => store.metadata = store.header.to_dataset_metadata(name, &attrs),
            Err(e) => log::warn!("LAS attribute sampling failed: {e}"),
        }
        Ok(store)
    }

    /// Opens a local or remote LAS/LAZ/COPC URI on desktop.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(uri: &str) -> Result<Self, BlockStoreError> {
        let trimmed = uri.trim().strip_prefix("file://").unwrap_or(uri.trim());
        let name = trimmed
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(trimmed);
        let lower = trimmed.to_ascii_lowercase();
        let source: Arc<dyn RangeSource + Send + Sync> = if lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("s3://")
            || lower.starts_with("gs://")
            || lower.starts_with("az://")
        {
            let url = crate::utils::remote::s3_to_https(trimmed);
            let runtime = crate::utils::executor::get_shared_tokio_rt();
            let len = runtime.block_on(crate::data::backends::http::fetch_url_size(&url))?;
            Arc::new(
                crate::data::backends::netcdf::pure::read_ahead::ReadAhead::new(
                    len,
                    move |offset, length| {
                        let req =
                            crate::data::backends::http::fetch_url_byte_range(&url, offset, length);
                        runtime
                            .block_on(req)
                            .map_err(hdf5_pure::FormatError::Source)
                    },
                ),
            )
        } else {
            let expanded = crate::utils::path::expand_tilde(trimmed);
            let file = std::fs::File::open(&expanded)
                .map_err(|e| format!("Failed to open '{}': {e}", expanded.display()))?;
            Arc::new(hdf5_pure::ReadSeekSource::new(file)?)
        };
        Self::from_source(source, name)
    }

    pub fn header(&self) -> &LasHeaderInfo {
        &self.header
    }

    pub fn source(&self) -> &Arc<dyn RangeSource + Send + Sync> {
        &self.source
    }

    /// Returns the LAZ/LAS chunk table, reading it once on first call.
    pub fn chunk_table(&self) -> Result<Arc<[ChunkSpan]>, String> {
        if let Some(cached) = self
            .chunks
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
        {
            return Ok(cached.clone());
        }
        let table: Arc<[ChunkSpan]> =
            Arc::from(read_laz_chunk_table(self.source.as_ref(), &self.header)?);
        *self.chunks.write().unwrap_or_else(|p| p.into_inner()) = Some(table.clone());
        Ok(table)
    }

    /// The COPC hierarchy with every page down to `max_level` read (all with `None`).
    pub fn copc_hierarchy(&self, max_level: Option<i32>) -> Result<Arc<CopcHierarchy>, String> {
        let covers = |h: &CopcHierarchy| {
            (h.pending_pages.values()).all(|e| max_level.is_some_and(|lim| e.key.level > lim))
        };
        if let Some(hier) = self
            .copc_hierarchy
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            && covers(hier)
        {
            return Ok(hier.clone());
        }
        let mut guard = self
            .copc_hierarchy
            .write()
            .unwrap_or_else(|p| p.into_inner());
        let Some(hier) = guard.as_mut() else {
            return Err("Not a COPC file".into());
        };
        Arc::make_mut(hier).expand_pages(self.source.as_ref(), max_level)?;
        Ok(hier.clone())
    }

    /// Bytes of decoded records kept now.
    pub fn record_bytes(&self) -> usize {
        self.record_bytes.load(Ordering::Relaxed)
    }

    /// The lazily expanded COPC hierarchy, for expansion by view (`refine.rs`).
    pub(super) fn copc_cell(&self) -> &RwLock<Option<Arc<CopcHierarchy>>> {
        &self.copc_hierarchy
    }

    pub(super) fn gps_origin_cell(&self) -> &OnceLock<Option<f64>> {
        &self.gps_origin
    }

    pub(super) fn color_scale_cell(&self) -> &OnceLock<super::color::ColorScale> {
        &self.color_scale
    }

    pub(super) fn record_cache(&self) -> std::sync::MutexGuard<'_, RecordCache> {
        self.record_cache.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl BlockStore for LasBlockStore {
    fn backend_name(&self) -> &str {
        &self.metadata.store_type
    }

    fn variables(&self) -> Result<Vec<String>, BlockStoreError> {
        Ok(self
            .metadata
            .variables
            .iter()
            .map(|v| v.name.clone())
            .collect())
    }

    fn inspect(&self) -> Result<DatasetMetadata, BlockStoreError> {
        Ok(self.metadata.clone())
    }

    fn variable_coordinates(
        &self,
        _variable: &VariableInfo,
    ) -> Result<HashMap<String, CoordValues>, BlockStoreError> {
        // Point coordinates are fetched per batch (never materialized as a single flat array
        // for tens of millions of points at open time).
        Ok(HashMap::new())
    }

    fn fetch_block(&self, request: &SliceRequest) -> Result<OctantBlock, BlockStoreError> {
        self.fetch_points(request)
    }

    fn as_point_source(&self) -> Option<&dyn crate::data::points::PointBatchSource> {
        Some(self)
    }
}
