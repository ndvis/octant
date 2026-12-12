//! Opening a file through the readers that read any byte source: classic NetCDF
//! (`classic/`) by its `CDF` signature, GRIB2 (`backends/grib/`) by its `GRIB` one, else
//! HDF5 (`pure/`: netCDF-4, HDF5, MATLAB v7.3).

use std::sync::Arc;

use super::reader::ArrayFileReader;
use super::sniff::{FileFormat, SNIFF_BYTES, sniff};
use crate::data::backends::grib::GribReader;
use crate::data::backends::netcdf::classic::ClassicReader;
use crate::data::backends::netcdf::pure::PureReader;
use crate::data::backends::range::RangeSource;
use crate::data::blocks::BlockStoreError;

/// An open file, shared by the store's reads.
pub type Shared = Arc<dyn ArrayFileReader + Send + Sync>;

/// Opens the file `source` reads, `name` naming it in errors.
pub fn open_source<S: RangeSource + Send + Sync + 'static>(
    source: S,
    name: &str,
) -> Result<Shared, BlockStoreError> {
    let len = source.len().min(SNIFF_BYTES as u64);
    let mut head = vec![0; len as usize];
    (source.read_at(0, &mut head)).map_err(|e| format!("Failed to read '{name}': {e}"))?;
    Ok(match sniff(&head) {
        FileFormat::Grib => Arc::new(GribReader::open(Box::new(source), name)?),
        FileFormat::Classic => Arc::new(ClassicReader::open(Box::new(source), name)?),
        FileFormat::Matlab | FileFormat::Hdf5 => Arc::new(PureReader::open(source, name)?),
    })
}

/// Opens the file at `path` on disk.
#[cfg(not(target_arch = "wasm32"))]
pub fn open_path(path: &str) -> Result<Shared, BlockStoreError> {
    let handle = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let source = crate::data::backends::range::FileSource::new(handle)
        .map_err(|e| format!("{path}: {e}"))?;
    open_source(source, path)
}
