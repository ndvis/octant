//! The reader over `hdf5-pure`: netCDF-4/HDF5 files (`netcdf4.rs`) in the browser's data
//! workers, and MATLAB v7.3 `.mat` files (`mat.rs`) on both targets. The file is read
//! lazily through a [`Source`]; its variables are described once, when it opens.

mod attrs;
mod groups;
mod mat;
mod netcdf4;

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod groups_tests;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod index_tests;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod mat_tests;

use std::collections::HashMap;

use hdf5_pure::{
    ChunkCacheConfig, ChunkIndex, Dataset, DatasetAccessProperties, Datatype, File,
    FileAccessProperties, FormatError, Group, Hyperslab, MetadataCacheConfig, NumericKind, Source,
    VariableLengthType,
};

use crate::backends::array_file::coord_read::{char_labels, clean_label};
use crate::backends::array_file::reader::{ArrayFileReader, FileVar, Raw, failed};
use crate::backends::range::RangeSource;
use crate::blocks::BlockStoreError;

/// Adapts any [`RangeSource`] into an [`hdf5_pure::Source`], confining `hdf5-pure` to this module.
struct Hdf5Source<S>(S);

impl<S: RangeSource> Source for Hdf5Source<S> {
    fn len(&self) -> u64 {
        self.0.len()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), FormatError> {
        self.0
            .read_at(offset, buf)
            .map_err(|e| FormatError::Source(e.to_string()))
    }
}

/// Parsed metadata kept per open file: a remote one would otherwise pay a round trip per read.
const METADATA_CACHE: usize = 16 << 20;
/// Decoded chunks kept per open file. In the browser every data worker reading the file
/// keeps its own, outside `MemoryBudget`, and a worker's memory never shrinks.
#[cfg(not(target_arch = "wasm32"))]
const CHUNK_CACHE: usize = 64 << 20;
#[cfg(target_arch = "wasm32")]
const CHUNK_CACHE: usize = 16 << 20;
/// Each dataset's decoded chunks and parsed chunk index, kept on its handle.
const CHUNKS: ChunkCacheConfig = ChunkCacheConfig::from_h5p_cache(521, CHUNK_CACHE);

/// A variable and the HDF5 dataset holding it, opened once: `hdf5-pure` keeps a dataset's
/// parsed chunk index and decoded chunks on its handle, so a handle per read would walk the
/// whole chunk index again each time (the entire file, for small chunks spread through it).
pub(super) struct Entry {
    var: FileVar,
    dataset: hdf5_pure::Dataset,
}

pub struct PureReader {
    globals: HashMap<String, String>,
    entries: Vec<Entry>,
    by_path: HashMap<String, usize>,
}

/// Why a file is refused, from its first bytes: MATLAB files before v7.3 are not HDF5.
/// (Classic NetCDF files go to `classic/`, `open.rs`.)
fn refusal(head: &[u8]) -> Option<&'static str> {
    let old_mat = head.starts_with(b"MATLAB 5.0 MAT-file") && !hdf5_pure::is_hdf5_bytes(head);
    old_mat.then_some(
        "MATLAB files before v7.3 are not supported: save it again with save(..., '-v7.3')",
    )
}

/// Fails on an HDF5 file netCDF-C must not open, its groups looping; other files pass.
#[cfg(not(target_arch = "wasm32"))]
pub fn refuse_loops<S: RangeSource + Send + Sync + 'static>(
    source: S,
) -> Result<(), BlockStoreError> {
    match File::from_source(Hdf5Source(source)) {
        Ok(file) => groups::refuse_loops(&file, false),
        Err(_) => Ok(()),
    }
}

impl PureReader {
    /// Opens the file `source` reads, `name` naming it in errors.
    pub fn open<S: RangeSource + Send + Sync + 'static>(
        source: S,
        name: &str,
    ) -> Result<Self, BlockStoreError> {
        let source = Hdf5Source(source);
        let mut head = vec![0; source.len().min(128) as usize];
        source
            .read_at(0, &mut head)
            .map_err(|e| failed(&format!("Failed to read '{name}'"), e))?;
        if let Some(why) = refusal(&head) {
            return Err(why.into());
        }
        let matlab = head.starts_with(b"MATLAB 7.3 MAT-file");
        let properties = FileAccessProperties::new()
            .with_metadata_cache(MetadataCacheConfig::new(METADATA_CACHE))
            .with_chunk_cache(CHUNKS);
        let file = File::from_source_with_options(source, properties)
            .map_err(|e| failed(&format!("Failed to open '{name}' as NetCDF-4/HDF5"), e))?;
        groups::refuse_loops(&file, matlab)?;
        let (globals, entries) = match matlab {
            true => mat::catalog(&file),
            false => netcdf4::catalog(&file),
        }
        .map_err(|e| failed(&format!("Failed to read '{name}'"), e))?;
        let by_path = (entries.iter().enumerate())
            .map(|(i, e)| (e.var.path.clone(), i))
            .collect();
        Ok(Self {
            globals,
            entries,
            by_path,
        })
    }

    fn dataset(&self, var: &FileVar) -> Result<&hdf5_pure::Dataset, BlockStoreError> {
        let entry = (self.by_path.get(&var.path))
            .and_then(|&i| self.entries.get(i))
            .ok_or_else(|| format!("Variable '{}' not found", var.path))?;
        Ok(&entry.dataset)
    }
}

impl ArrayFileReader for PureReader {
    fn global_attributes(&self) -> HashMap<String, String> {
        self.globals.clone()
    }

    fn variables(&self) -> Vec<FileVar> {
        self.entries.iter().map(|e| e.var.clone()).collect()
    }

    fn variable(&self, path: &str) -> Option<FileVar> {
        let i = *self.by_path.get(path.trim_matches('/'))?;
        Some(self.entries.get(i)?.var.clone())
    }

    fn read(
        &self,
        var: &FileVar,
        start: &[usize],
        count: &[usize],
    ) -> Result<Raw, BlockStoreError> {
        let ds = self.dataset(var)?;
        let start: Vec<u64> = start.iter().map(|&s| s as u64).collect();
        let count: Vec<u64> = count.iter().map(|&c| c as u64).collect();
        let region = Hyperslab::starting_at(&start).with_count(&count);
        let what = || format!("Failed reading '{}'", var.path);
        Ok(match var.data_type {
            "float32" => Raw::F32(ds.read_region(region).map_err(|e| failed(&what(), e))?),
            _ => Raw::F64(ds.read_region(region).map_err(|e| failed(&what(), e))?),
        })
    }

    fn labels(&self, var: &FileVar) -> Option<Vec<String>> {
        let ds = self.dataset(var).ok()?;
        let labels: Vec<String> = match (var.data_type, var.dims.as_slice()) {
            ("string", [_]) => ds
                .read_string()
                .ok()?
                .iter()
                .map(|s| clean_label(s))
                .collect(),
            ("char", [(_, rows), (_, width)]) if *width > 0 => {
                char_labels(&ds.read_raw().ok()?, *rows, *width)
            }
            _ => return None,
        };
        (!labels.is_empty()).then_some(labels)
    }
}

/// The type name netCDF-C gives `dtype` (one-byte fixed text is `NC_CHAR`, longer text and
/// variable-length strings are strings).
pub(super) fn type_name(dtype: &Datatype) -> &'static str {
    use {Datatype as D, NumericKind as N};
    match (dtype.numeric_kind(), dtype) {
        (Some(N::F32), _) => "float32",
        (Some(N::F64), _) => "float64",
        (Some(N::I8), _) => "int8",
        (Some(N::I16), _) => "int16",
        (Some(N::I32), _) => "int32",
        (Some(N::I64), _) => "int64",
        (Some(N::U8), _) => "uint8",
        (Some(N::U16), _) => "uint16",
        (Some(N::U32), _) => "uint32",
        (Some(N::U64), _) => "uint64",
        (None, D::String(s)) if s.size().get() == 1 => "char",
        (None, D::String(_) | D::VariableLength(VariableLengthType::String(_))) => "string",
        (None, D::Compound(_)) => "compound",
        (None, D::Enumeration(_)) => "enum",
        _ => "opaque",
    }
}

/// `ds`'s shape, `None` when a length does not fit `usize` (32 bits in the browser).
pub(super) fn shape_of(ds: &hdf5_pure::Dataset) -> Result<Option<Vec<usize>>, hdf5_pure::Error> {
    Ok((ds.shape()?.into_iter())
        .map(|n| usize::try_from(n).ok())
        .collect())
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

/// `ds`'s chunk shape, `None` when it is stored as one piece (or a length does not fit
/// `usize`).
pub(super) fn chunks_of(ds: &hdf5_pure::Dataset) -> Option<Vec<usize>> {
    let chunks = ds.chunk_shape().ok().flatten()?;
    chunks
        .into_iter()
        .map(|n| usize::try_from(n).ok())
        .collect()
}
