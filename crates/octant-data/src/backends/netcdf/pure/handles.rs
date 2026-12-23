//! What a walk over a file finds: its variables' dataset handles, and one limit on the decoded chunks they keep.
//!
//! `hdf5-pure` keeps a dataset's decoded chunks on its handle, up to [`super::CHUNK_CACHE`],
//! and cannot empty that cache: a handle opened again starts with an empty one.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use hdf5_pure::{ChunkIndex, Dataset, DatasetAccessProperties, File, Group};

use super::CHUNKS;
use crate::backends::array_file::reader::FileVar;

/// A variable and the HDF5 dataset holding it, opened once: `hdf5-pure` keeps a dataset's
/// parsed chunk index and decoded chunks on its handle, so a handle per read would walk the
/// whole chunk index again each time (the entire file, for small chunks spread through it).
pub(super) struct Entry {
    pub(super) var: FileVar,
    /// The dataset's path in the file, which `var.path` may differ from.
    stored: String,
    dataset: Mutex<Dataset>,
}

impl Entry {
    pub(super) fn new(var: FileVar, stored: String, dataset: Dataset) -> Self {
        let dataset = Mutex::new(dataset);
        Self {
            var,
            stored,
            dataset,
        }
    }

    /// The dataset's handle; clones share its chunks.
    pub(super) fn dataset(&self) -> Dataset {
        let dataset = self.dataset.lock().unwrap_or_else(PoisonError::into_inner);
        dataset.clone()
    }

    fn cached_bytes(&self) -> usize {
        self.dataset().chunk_cache_stats().cached_bytes()
    }

    /// Lets the decoded chunks go, by opening the dataset again.
    fn drop_chunks(&self, file: &File) {
        let config = self.dataset().chunk_cache_config();
        let access = DatasetAccessProperties::new().with_chunk_cache(config);
        if let Ok(fresh) = file.dataset_with_options(&self.stored, access) {
            *self.dataset.lock().unwrap_or_else(PoisonError::into_inner) = fresh;
        }
    }
}

/// What a walk over a file finds.
#[derive(Default)]
pub(super) struct Catalog {
    pub(super) globals: HashMap<String, String>,
    pub(super) entries: Vec<Entry>,
    /// Whether it holds dimension scales.
    pub(super) has_scales: bool,
    /// Whether its groups loop, or were not all read and so may.
    pub(super) may_loop: bool,
}

/// Which entries hold decoded chunks, the least recently read first.
pub(super) struct ChunkLimit {
    pub(super) bytes: usize,
    holding: Mutex<Vec<usize>>,
}

impl ChunkLimit {
    pub(super) fn new(bytes: usize) -> Self {
        let holding = Mutex::default();
        Self { bytes, holding }
    }

    /// Notes that `entries[read]` was read, and drops the chunks of those read longest ago
    /// while all hold more than the limit.
    pub(super) fn after_read(&self, file: &File, entries: &[Entry], read: usize) {
        let bytes = |i: usize| entries.get(i).map_or(0, Entry::cached_bytes);
        let mut holding = self.holding.lock().unwrap_or_else(PoisonError::into_inner);
        holding.retain(|&i| i != read);
        if bytes(read) > 0 {
            holding.push(read);
        }
        let mut total: usize = holding.iter().map(|&i| bytes(i)).sum();
        while total > self.bytes && holding.len() > 1 {
            let oldest = holding.remove(0);
            total = total.saturating_sub(bytes(oldest));
            if let Some(entry) = entries.get(oldest) {
                entry.drop_chunks(file);
            }
        }
    }
}

/// `ds`, `name` in `group`, opened again without a parsed chunk index when a version 1 B-tree
/// indexes its chunks: `hdf5-pure` (the fork `Cargo.toml` patches in) then descends the tree to
/// each read's window, where parsing the whole index walks every node, the whole file for small
/// chunks spread through it. Other indexes keep theirs, parsed once.
pub(super) fn windowed(group: &Group, name: &str, ds: Dataset) -> Dataset {
    if !matches!(ds.chunk_index(), Ok(Some(ChunkIndex::BTreeV1))) {
        return ds;
    }
    let access = DatasetAccessProperties::new().with_chunk_cache(CHUNKS.with_index_cache(false));
    group.dataset_with_options(name, access).unwrap_or(ds)
}
