//! Desktop NetCDF storage backend: local NetCDF files (classic and netCDF-4) through
//! netCDF-C; MATLAB v7.3 `.mat` files, other HDF5 files, GRIB2 files (`backends/grib/`) and
//! remote (`http(s)://`, `s3://`) files through the readers of any byte source, the remote
//! ones read by ranged requests.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use super::open::{Shared, open_path, open_source};
use super::reader::ArrayFileReader;
use super::sniff::{FileFormat, SNIFF_BYTES, sniff};
use crate::backends::netcdf::c_reader::CReader;
use crate::backends::range::{RangeSource, open_http};
use crate::blocks::BlockStoreError;

#[derive(Clone)]
pub struct ArrayFileBlockStore {
    pub(crate) file_path: String,
    /// The file open in a pure-Rust reader (GRIB2, MATLAB v7.3, other HDF5, or remote);
    /// local NetCDF files are opened by netCDF-C per read.
    pure: Arc<Mutex<Option<Opened>>>,
}

/// A file open in a pure-Rust reader, which keeps its metadata and decoded chunks.
struct Opened {
    reader: Shared,
    /// The local file's [`stamp`] when it was opened.
    stamp: Option<(u64, SystemTime)>,
}

/// The length and modification time of the file at `path`, which change when it is written
/// again. `None` when they cannot be read, as for a remote file.
fn stamp(path: &str) -> Option<(u64, SystemTime)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

impl std::fmt::Debug for ArrayFileBlockStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArrayFileBlockStore")
            .field("file_path", &self.file_path)
            .finish()
    }
}

/// Whether the file at `path` goes to the pure-Rust readers: GRIB2, MATLAB, and HDF5 not
/// written through netCDF-4, whose attributes netCDF-C may fail to read (the `netcdf` crate
/// then panics) or abort on. netCDF-4 files, classic ones, and files `hdf5-pure` cannot
/// read stay with netCDF-C.
///
/// shortcut: soft and external links in the files sent to `hdf5-pure` are not listed: it skips
/// them and has no call naming them; list them, or send such files to netCDF-C, once it does.
pub(super) fn is_pure_only(path: &Path) -> bool {
    match sniffed(path) {
        Some(FileFormat::Hdf5) => written_by_netcdf4(path) == Some(false),
        Some(format) => format.is_pure_only(),
        None => false,
    }
}

/// The format of the file at `path` by its first bytes (`None`: unreadable).
fn sniffed(path: &Path) -> Option<FileFormat> {
    use std::io::Read;
    let mut head = Vec::with_capacity(SNIFF_BYTES);
    let file = std::fs::File::open(path).ok()?;
    file.take(SNIFF_BYTES as u64).read_to_end(&mut head).ok()?;
    Some(sniff(&head))
}

/// The local file at `path` in a pure-Rust reader, or `None` when it is netCDF-C's to read:
/// NetCDF files, and HDF5 ones it reads better ([`ArrayFileReader::better_in_netcdf_c`]) or
/// that `hdf5-pure` fails on, when it describes all their variables.
///
/// shortcut: a file `hdf5-pure` fails on is not checked for group loops, which netCDF-C never
/// returns from; check once `hdf5-pure` can walk groups past what it fails on.
fn open_pure_only(path: &str) -> Result<Option<Opened>, BlockStoreError> {
    let local = Path::new(path);
    if !is_pure_only(local) {
        // Verify that the file can be opened and parsed by netcdf
        with_netcdf_c(path, |_| Ok(()))?;
        return Ok(None);
    }
    let stamp = stamp(path);
    match open_path(path) {
        Ok(reader) if reader.better_in_netcdf_c() && netcdf_c_describes(path) => Ok(None),
        Ok(reader) => Ok(Some(Opened { reader, stamp })),
        Err(e) if sniffed(local) == Some(FileFormat::Hdf5) && netcdf_c_describes(path) => {
            log::info!("'{path}' is read through netCDF-C: {e}");
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Whether the HDF5 file at `path` was written through netCDF-4 (`None`: unreadable).
fn written_by_netcdf4(path: &Path) -> Option<bool> {
    let handle = std::fs::File::open(path).ok()?;
    let source = crate::backends::range::FileSource::new(handle).ok()?;
    crate::backends::netcdf::pure::written_by_netcdf4(source)
}

impl ArrayFileBlockStore {
    fn new(file_path: String, pure: Option<Opened>) -> Self {
        let pure = Arc::new(Mutex::new(pure));
        Self { file_path, pure }
    }

    /// Opens a NetCDF, HDF5 or MATLAB v7.3 dataset from a local filesystem path, or a
    /// NetCDF-4/HDF5 one from an `http(s)` URL.
    pub fn open_local(path: &str) -> Result<Self, BlockStoreError> {
        let remote = ["s3://", "gs://", "https://", "http://"];
        if remote
            .iter()
            .any(|s| crate::utils::remote::strip_scheme(path, s).is_some())
        {
            let reader = open_remote(&crate::utils::remote::s3_as_https(path), path)?;
            let opened = Opened {
                reader,
                stamp: None,
            };
            return Ok(Self::new(path.to_owned(), Some(opened)));
        }
        let clean_path = path
            .strip_prefix("file://")
            .or_else(|| path.strip_prefix("netcdf://"))
            .or_else(|| path.strip_prefix("hdf5://"))
            .unwrap_or(path)
            .trim()
            .trim_matches('\'')
            .trim_matches('"');
        let p = crate::utils::expand_tilde(clean_path);
        if !p.exists() {
            return Err(format!("File not found: {}", p.display()).into());
        }
        if p.is_dir() {
            return Err(format!(
                "'{}' is a directory. Please specify a .nc / .h5 / .hdf5 / .cdf / .mat / .grib2 file path.",
                p.display()
            )
            .into());
        }
        let file_path = p.to_string_lossy().to_string();
        let pure = open_pure_only(&file_path)?;
        Ok(Self::new(file_path, pure))
    }

    /// The file at `path` read by the pure-Rust readers, whatever it holds, for parity tests.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn open_pure(path: &str) -> Result<Self, BlockStoreError> {
        let opened = Opened {
            stamp: stamp(path),
            reader: open_path(path)?,
        };
        Ok(Self::new(path.to_owned(), Some(opened)))
    }

    pub fn file_path(&self) -> &str {
        &self.file_path
    }

    /// The open pure-Rust reader, `None` for netCDF-C; opened again when the file was written
    /// since, as what it keeps then describes the old one.
    pub(super) fn pure_reader(&self) -> Result<Option<Shared>, BlockStoreError> {
        let mut pure = self.pure.lock().unwrap_or_else(PoisonError::into_inner);
        let written = |o: &Opened| stamp(&self.file_path).is_some_and(|now| o.stamp != Some(now));
        if pure.as_ref().is_some_and(written) {
            *pure = open_pure_only(&self.file_path)?;
        }
        Ok(pure.as_ref().map(|o| o.reader.clone()))
    }

    /// Runs `f` on the file's reader.
    pub(super) fn with_reader<R>(
        &self,
        f: impl FnOnce(&dyn ArrayFileReader) -> Result<R, BlockStoreError>,
    ) -> Result<R, BlockStoreError> {
        match self.pure_reader()? {
            Some(reader) => f(reader.as_ref()),
            None => with_netcdf_c(&self.file_path, |r| f(r)),
        }
    }
}

/// Whether netCDF-C describes every variable of the file at `path`.
fn netcdf_c_describes(path: &str) -> bool {
    let describe = |r: &CReader| {
        r.global_attributes();
        r.variables();
        Ok(())
    };
    with_netcdf_c(path, describe).is_ok()
}

/// Runs `f` on the file at `path` open in netCDF-C. The `netcdf` crate's iterators unwrap
/// netCDF-C's errors (an attribute it cannot describe panics), so a panic becomes an error.
pub(super) fn with_netcdf_c<R>(
    path: &str,
    f: impl FnOnce(&CReader) -> Result<R, BlockStoreError>,
) -> Result<R, BlockStoreError> {
    let run = || {
        CReader::open(path)
            .and_then(|r| f(&r))
            .map_err(|e| e.to_string())
    };
    Ok(crate::utils::executor::catch_panic(run)?)
}

/// The remote file at `url`, `name` naming it in errors; a GRIB file through its sidecar
/// index when it has one (`grib::sidecar_offsets`), its messages' heads read in parallel.
pub(crate) fn open_remote(url: &str, name: &str) -> Result<Shared, BlockStoreError> {
    let source = open_http(url)?;
    if crate::utils::path::is_grib_name(&url.to_ascii_lowercase())
        && let Some(offsets) = crate::backends::grib::sidecar_offsets(url, source.len())
    {
        use crate::backends::grib::GribReader;
        // An index not matching its file (rewritten since) is passed over for a scan.
        match GribReader::open_at(Box::new(source), name, &offsets) {
            Ok(reader) => return Ok(std::sync::Arc::new(reader)),
            Err(e) => log::warn!("'{name}': its sidecar index does not fit, scanning: {e}"),
        }
        return open_source(open_http(url)?, name);
    }
    open_source(source, name)
}
