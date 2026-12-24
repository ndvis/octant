//! Where the data comes from: the open datasets, the block cache and
//! prefetcher, the coordinate loader and metadata on its way in.

use crate::data::DatasetMetadata;

pub struct DataContext {
    pub dataset_manager: crate::data::DatasetManager,
    /// The source id of the staged dataset: its target field may hold another
    /// being typed.
    pub staged_source: String,
    /// The names of the combined variables the Variables panel lists, by
    /// source id.
    pub rgb_rasters: std::collections::BTreeMap<String, Vec<String>>,
    pub block_cache: crate::data::BlockCache,
    pub block_prefetcher: crate::data::BlockPrefetcher,
    /// Reads a variable's coordinates in the background when it is chosen.
    pub coordinate_loader: crate::data::blocks::CoordinateLoader,
    /// Incremented whenever coordinates arrive; keys caches built from them.
    pub coordinates_revision: u64,
    pub max_cache_mb: usize,
    pub block_window_size: usize,
    pub prefetch_threads: usize,
    /// The OME-Zarr plate being browsed, while a plate or one of its fields is open.
    pub plate: Option<super::plate::PlateState>,
    pub metadata_rx: Option<
        std::sync::mpsc::Receiver<Result<(DatasetMetadata, crate::data::StoreHandle), String>>,
    >,
    pub is_loading: bool,
}

impl Default for DataContext {
    fn default() -> Self {
        // The block cache's default budget (1 GB), on the desktop and in the
        // browser: it bounds how much of a selected range prefetch keeps.
        let default_cache_mb = 1024;
        Self {
            dataset_manager: crate::data::DatasetManager::new(),
            staged_source: String::new(),
            rgb_rasters: Default::default(),
            block_cache: crate::data::BlockCache::new(default_cache_mb * 1024 * 1024),
            block_prefetcher: crate::data::BlockPrefetcher::new(),
            coordinate_loader: crate::data::blocks::CoordinateLoader::default(),
            coordinates_revision: 0,
            max_cache_mb: default_cache_mb,
            block_window_size: 32,
            prefetch_threads: 16,
            plate: None,
            metadata_rx: None,
            is_loading: false,
        }
    }
}
