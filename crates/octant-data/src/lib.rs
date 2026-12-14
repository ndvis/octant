#![cfg_attr(target_arch = "wasm32", allow(clippy::arc_with_non_send_sync))]
#![cfg_attr(
    test,
    allow(clippy::unwrap_used, clippy::expect_used, clippy::dbg_macro)
)]

pub(crate) use octant_i18n as i18n;

pub mod backends;
pub mod block_orientation;
#[cfg(test)]
mod block_orientation_tests;
pub mod blocks;
pub mod calibration;
pub mod codecs;
pub mod coordinates;
pub mod crs;
pub mod dataset;
pub mod metadata;
pub mod multiscale;
pub mod notice;
pub mod octant_block;
pub mod ome;
pub mod points;
pub mod points_details;
pub mod points_job;
#[cfg(test)]
mod points_tests;
pub mod procedural;
pub mod render;
pub mod slice_request;
pub mod slicing;
pub mod store_kind;
#[cfg(test)]
pub(crate) mod test_stores;
pub mod utils;
pub mod worker;

/// Default upper bound (in bytes) on a single materialized 2D/3D slice buffer.
pub const MAX_SLICE_BUFFER_BYTES: usize = 128 * 1024 * 1024;
/// [`MAX_SLICE_BUFFER_BYTES`] in `f32` elements.
pub const MAX_SLICE_BUFFER_ELEMENTS: usize = MAX_SLICE_BUFFER_BYTES / std::mem::size_of::<f32>();

pub use store_kind::StoreKind;

pub use blocks::{
    BlockCache, BlockCacheKey, BlockLoader, BlockPrefetcher, BlockRequest, BlockStore,
    BlockStoreError, PrefetchResult, ProgressCallback, VariableCacheSummary,
};
pub use calibration::DataCalibration;
pub use coordinates::{
    CartesianTopology, CoordinateGrid, CurvilinearTopology, DggsEllipsoid, DggsMetadata,
    GridTopology, HealpixTopology, Irregular1DTopology,
};
pub use dataset::{
    DataSource, DataSourceKind, Dataset, DatasetManager, SourceFactory, StoreHandle,
};
pub use metadata::{
    CoordValue, CoordValues, DatasetMetadata, SpacingCheck, VariableInfo, VariableTreeGroup,
};
pub use octant_block::OctantBlock;
pub use procedural::{
    KnownTruth4DParams, eval_known_truth_4d, generate_clenshaw_curtis_2d,
    generate_clenshaw_curtis_coords, generate_gaussian_coords, generate_gaussian_grid_2d,
    generate_known_truth_4d_block, generate_procedural_matrix, generate_procedural_volume_3d,
    generate_procedural_volume_4d, generate_stepped_resolution_2d,
    generate_stepped_resolution_coords, generate_stretched_regional_2d,
    generate_stretched_regional_coords, get_known_truth_4d_center,
};
pub use render::{
    AggregationOp, MatrixData, MatrixPyramid, PyramidLevel, ResampledTile, SpatialLayout,
    ViewportRequest, ViewportResampler, VolumeData,
};
pub use slice_request::{DimensionSelection, SliceRequest};
