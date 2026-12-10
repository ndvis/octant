//! LiDAR point cloud backend (`.las`, `.laz`, `.copc.laz`).
//!
//! Reads headers, VLRs, CRS, extra bytes, LAZ chunk tables, and COPC octree hierarchies
//! over any `RangeSource` (local disk, HTTP/S3 range requests, or browser worker files).

pub mod attributes;
pub mod batches;
#[cfg(test)]
mod bounds_tests;
mod bytes;
pub mod chunks;
pub mod classes;
mod color;
pub mod columns;
pub mod copc;
pub mod crs;
mod decompress;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod dev_files_tests;
pub mod extra_bytes;
pub mod header;
#[cfg(test)]
mod header_checks_tests;
mod hover;
pub mod layout;
#[cfg(test)]
mod layout_tests;
mod metadata;
mod point_range;
mod presence;
pub mod record_cache;
pub mod records;
mod refine;
pub mod store;
#[cfg(test)]
pub mod test_files;
#[cfg(test)]
mod tests;
mod vlrs;
mod voxel_key;
#[cfg(target_arch = "wasm32")]
pub mod wasm;

pub use store::LasBlockStore;
