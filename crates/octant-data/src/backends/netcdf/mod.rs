//! NetCDF / HDF5 / MATLAB v7.3 format readers implementing `array_file::ArrayFileReader`.
//!
//! - `c_reader.rs`: desktop netCDF-C FFI reader.
//! - `classic/`: pure-Rust classic NetCDF (CDF-1, CDF-2, CDF-5) reader over `backends::range`.
//! - `pure/`: pure-Rust HDF5 / NetCDF-4 / MATLAB v7.3 reader over `hdf5-pure`.

#[cfg(not(target_arch = "wasm32"))]
pub mod attrs;
#[cfg(not(target_arch = "wasm32"))]
pub mod c_reader;
pub mod classic;
pub mod pure;

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod calibration_tests;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod chunk_tests;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod classic_tests;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod coord_tests;
#[cfg(all(test, unix))]
mod load_bench_tests;
#[cfg(all(any(test, feature = "test-support"), not(target_arch = "wasm32")))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub mod test_support;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod tests;
