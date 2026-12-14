//! TIFF and Cloud-Optimized GeoTIFF (COG) storage backend.

pub mod bands;
pub mod blit;
pub mod coords;
pub mod decode;
mod ifd_check;
mod ifd_fields;
pub mod inspect;
pub mod palette;
pub mod reader;
pub mod scale;
pub mod slicing;
pub mod store;
pub mod wasm;

#[cfg(test)]
mod axes_tests;
#[cfg(test)]
mod band_window_tests;
#[cfg(test)]
mod ifd_check_tests;
#[cfg(test)]
mod ifd_parity_tests;
#[cfg(test)]
mod scale_tests;
#[cfg(any(test, feature = "test-support"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub mod test_utils;
#[cfg(test)]
pub mod tests;

pub use inspect::inspect_tiff;
pub use store::GeoTiffBlockStore;
pub use wasm::{WasmGeoTiffBlockStore, inspect_wasm_remote_geotiff};
