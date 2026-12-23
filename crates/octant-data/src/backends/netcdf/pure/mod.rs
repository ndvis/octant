//! The reader over `hdf5-pure`: netCDF-4/HDF5 files (`netcdf4.rs`) in the browser's data
//! workers, and on the desktop remote ones and local HDF5 not written through netCDF-4;
//! MATLAB v7.3 `.mat` files (`mat.rs`) on both targets. The file is read
//! lazily through a [`Source`]; its variables are described once, when it opens.

mod attrs;
mod groups;
#[cfg(test)]
mod handle_tests;
mod handles;
mod mat;
mod netcdf4;

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod index_tests;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod mat_tests;
#[cfg(test)]
pub(crate) mod netcdf_c_files;
#[cfg(test)]
pub(crate) mod test_files;
#[cfg(test)]
mod walk_tests;

use std::collections::HashMap;

use hdf5_pure::{
    ChunkCacheConfig, ContiguousStorage, Dataset, Datatype, File, FileAccessProperties,
    FormatError, Hyperslab, Layout, MetadataCacheConfig, NumericKind, Source, VariableLengthType,
};

use groups::GroupBudget;
use handles::{Catalog, ChunkLimit, Entry, windowed};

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
/// Decoded chunks kept per dataset. In the browser every data worker reading the file
/// keeps its own, outside `MemoryBudget`, and a worker's memory never shrinks.
#[cfg(not(target_arch = "wasm32"))]
const CHUNK_CACHE: usize = 64 << 20;
#[cfg(target_arch = "wasm32")]
const CHUNK_CACHE: usize = 16 << 20;
/// Each dataset's decoded chunks and parsed chunk index, kept on its handle.
const CHUNKS: ChunkCacheConfig = ChunkCacheConfig::from_h5p_cache(521, CHUNK_CACHE);

/// Decoded chunks all of an open file's datasets keep between them (`handles.rs`).
const CHUNK_LIMIT: usize = 4 * CHUNK_CACHE;

pub struct PureReader {
    file: File,
    catalog: Catalog,
    by_path: HashMap<String, usize>,
    chunk_limit: ChunkLimit,
}

/// Why a file is refused, from its first bytes: MATLAB files before v7.3 are not HDF5.
/// (Classic NetCDF files go to `classic/`, `open.rs`.)
fn refusal(head: &[u8]) -> Option<&'static str> {
    let old_mat = head.starts_with(b"MATLAB 5.0 MAT-file") && !hdf5_pure::is_hdf5_bytes(head);
    old_mat.then_some(
        "MATLAB files before v7.3 are not supported: save it again with save(..., '-v7.3')",
    )
}

/// Whether the file `source` reads was written through netCDF-4: `_NCProperties` on its root,
/// which netCDF-C (4.4.1 and later) and h5netcdf write. `None` when `hdf5-pure` cannot read
/// the root.
#[cfg(not(target_arch = "wasm32"))]
pub fn written_by_netcdf4<S: RangeSource + Send + Sync + 'static>(source: S) -> Option<bool> {
    let file = File::from_source(Hdf5Source(source)).ok()?;
    Some(file.root().attr("_NCProperties").ok()?.is_some())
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
        let catalog = match matlab {
            true => mat::catalog(&file),
            false => netcdf4::catalog(&file),
        }
        .map_err(|e| failed(&format!("Failed to read '{name}'"), e))?;
        let by_path = (catalog.entries.iter().enumerate())
            .map(|(i, e)| (e.var.path.clone(), i))
            .collect();
        Ok(Self {
            file,
            catalog,
            by_path,
            chunk_limit: ChunkLimit::new(CHUNK_LIMIT),
        })
    }

    /// `var`'s entry and its place among them.
    fn entry(&self, var: &FileVar) -> Result<(usize, &Entry), BlockStoreError> {
        let found = (self.by_path.get(&var.path))
            .and_then(|&i| Some((i, self.catalog.entries.get(i)?)))
            .ok_or_else(|| format!("Variable '{}' not found", var.path))?;
        Ok(found)
    }
}

impl ArrayFileReader for PureReader {
    fn global_attributes(&self) -> HashMap<String, String> {
        self.catalog.globals.clone()
    }

    fn variables(&self) -> Vec<FileVar> {
        let entries = self.catalog.entries.iter();
        entries.map(|e| e.var.clone()).collect()
    }

    fn variable(&self, path: &str) -> Option<FileVar> {
        let i = *self.by_path.get(path.trim_matches('/'))?;
        Some(self.catalog.entries.get(i)?.var.clone())
    }

    fn read(
        &self,
        var: &FileVar,
        start: &[usize],
        count: &[usize],
    ) -> Result<Raw, BlockStoreError> {
        let (i, entry) = self.entry(var)?;
        let ds = entry.dataset();
        let start: Vec<u64> = start.iter().map(|&s| s as u64).collect();
        let count: Vec<u64> = count.iter().map(|&c| c as u64).collect();
        let region = Hyperslab::starting_at(&start).with_count(&count);
        let what = || format!("Failed reading '{}'", var.path);
        let raw = match var.data_type {
            "float32" => Raw::F32(ds.read_region(region).map_err(|e| failed(&what(), e))?),
            _ => Raw::F64(ds.read_region(region).map_err(|e| failed(&what(), e))?),
        };
        (self.chunk_limit).after_read(&self.file, &self.catalog.entries, i);
        Ok(raw)
    }

    /// It cannot read `DIMENSION_LIST`, so it guesses which scale is whose dimension, nor
    /// values stored outside the file. netCDF-C never returns from groups that loop.
    fn better_in_netcdf_c(&self) -> bool {
        let elsewhere = |ds: Dataset| match ds.layout() {
            Ok(Layout::Virtual) => true,
            Ok(Layout::Contiguous { storage, .. }) => storage == ContiguousStorage::External,
            _ => false,
        };
        let Catalog {
            entries,
            has_scales,
            may_loop,
            globals: _,
        } = &self.catalog;
        !may_loop && (*has_scales || entries.iter().any(|e| elsewhere(e.dataset())))
    }

    fn labels(&self, var: &FileVar) -> Option<Vec<String>> {
        let ds = self.entry(var).ok()?.1.dataset();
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

/// `ds`'s chunk shape, `None` when it is stored as one piece (or a length does not fit
/// `usize`).
pub(super) fn chunks_of(ds: &hdf5_pure::Dataset) -> Option<Vec<usize>> {
    let chunks = ds.chunk_shape().ok().flatten()?;
    chunks
        .into_iter()
        .map(|n| usize::try_from(n).ok())
        .collect()
}
