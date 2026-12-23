//! Shared single-file N-D array backend (`ArrayFileBlockStore`): classic NetCDF,
//! NetCDF-4/HDF5, MATLAB v7.3, and GRIB2 all implement [`reader::ArrayFileReader`].
//! Inspection, coordinate discovery, calibration, slicing, and orientation run once
//! above that seam, on both desktop and browser data workers.

pub mod coord_read;
pub mod coord_scan;
pub mod coords;
pub mod inspect;
pub mod open;
pub mod reader;
pub mod slice;
pub mod sniff;
#[cfg(not(target_arch = "wasm32"))]
pub mod store_desktop;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod store_desktop_tests;
#[cfg(target_arch = "wasm32")]
pub mod store_wasm;

#[cfg(not(target_arch = "wasm32"))]
pub use store_desktop::ArrayFileBlockStore;

#[cfg(target_arch = "wasm32")]
pub use store_wasm::ArrayFileBlockStore;
