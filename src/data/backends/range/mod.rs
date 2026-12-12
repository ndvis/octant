//! Format-neutral byte-range I/O and read-ahead caching shared by single-file backends
//! (NetCDF, HDF5, MATLAB, GRIB2, LAS/LAZ/COPC) on desktop and in browser data workers.

#[cfg(not(target_arch = "wasm32"))]
mod file;
#[cfg(not(target_arch = "wasm32"))]
mod http;
pub mod read_ahead;
#[cfg(target_arch = "wasm32")]
mod worker;

use std::fmt;

#[cfg(not(target_arch = "wasm32"))]
pub use file::FileSource;
#[cfg(not(target_arch = "wasm32"))]
pub use http::open_http;
pub use read_ahead::{BLOCK, ReadAhead};
#[cfg(target_arch = "wasm32")]
pub use worker::{WorkerSource, open_worker};

/// Failure reading bytes from a [`RangeSource`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeError(String);

impl RangeError {
    pub fn new(msg: impl Into<String>) -> Self {
        Self(msg.into())
    }
}

impl fmt::Display for RangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RangeError {}

impl From<String> for RangeError {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl From<&str> for RangeError {
    fn from(s: &str) -> Self {
        Self(s.to_owned())
    }
}

impl From<std::io::Error> for RangeError {
    fn from(e: std::io::Error) -> Self {
        Self(e.to_string())
    }
}

/// Random-access byte source of known length.
///
/// Reads may go through a read-ahead cache (`read_at`) or skip it (`read_direct`) when
/// accesses are far apart (classic NetCDF records, GRIB message heads, LAS chunks).
pub trait RangeSource {
    /// Total length of the source in bytes.
    fn len(&self) -> u64;

    /// Whether the source has zero bytes.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Fills `buf` with bytes starting at `offset`.
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), RangeError>;

    /// Fills `buf` from `offset`, bypassing any read-ahead cache.
    fn read_direct(&self, offset: u64, buf: &mut [u8]) -> Result<(), RangeError> {
        self.read_at(offset, buf)
    }
}
