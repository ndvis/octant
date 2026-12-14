//! Format-agnostic scattered point cloud batches (`PointBatch`) and store trait (`PointBatchSource`).
//!
//! Nothing here mentions LAS, LAZ, or COPC so NetCDF, Zarr, Icechunk, and GRIB point datasets
//! land on the exact same `PointsRenderer` and hover pipeline unchanged.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::blocks::BlockStoreError;
use crate::blocks::store::MaybeSendSync;
pub use crate::points_details::PointHoverDetails;
use crate::points_job::{BatchRef, Fields};

/// One batch's reloaded colour column `(batch_id, values, optional_value_origin)`.
pub type BatchColorUpdate = (u64, Arc<[f32]>, Option<f64>);

/// One batch's reloaded scalar column `(batch_id, values)`.
pub type BatchColumnUpdate = (u64, Arc<[f32]>);

/// Opaque backend locator for one loaded batch, used to reload a single attribute column
/// or decode a full point record on hover without the renderer knowing the file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PointBatchLocator {
    /// Byte offset (or chunk index) inside the source.
    pub offset: u64,
    /// Byte length of the chunk/node payload.
    pub byte_size: u64,
    /// Number of points in the chunk/node.
    pub point_count: usize,
    /// Global point index of the first point in this batch (for footer display).
    pub first_point: u64,
}

/// One loaded batch of scattered 3D points, ready to upload to its own GPU buffers.
#[derive(Debug, Clone)]
pub struct PointBatch {
    /// Stable unique batch identifier (e.g. chunk index or packed octree key).
    pub id: u64,
    /// World-space `f64` origin subtracted from `positions` so `f32` preserves precision.
    pub origin: [f64; 3],
    /// Interleaved `[x, y, z, ...]` offsets from `origin` (`len == 3 * point_count`).
    pub positions: Arc<[f32]>,
    /// Colour attribute values (`len == point_count`, `NaN` for missing).
    pub color: Arc<[f32]>,
    /// Optional size attribute values (`len == point_count`, `NaN` for missing).
    pub size: Option<Arc<[f32]>>,
    /// World-space `[min, max]` bounding box of this batch.
    pub bounds: ([f64; 3], [f64; 3]),
    /// For `GpsTime` or offset scalar variables, the `f64` origin subtracted from `color`.
    pub value_origin: Option<f64>,
    /// Backend locator for lazy column reload and hover full-record decode.
    pub locator: Option<PointBatchLocator>,
}

impl PointBatch {
    pub fn point_count(&self) -> usize {
        self.positions.len() / 3
    }

    /// Approximate CPU memory footprint in bytes (for budget accounting).
    pub fn cpu_bytes(&self) -> usize {
        let pos = self.positions.len().saturating_mul(4);
        let col = self.color.len().saturating_mul(4);
        let sz = self.size.as_ref().map_or(0, |s| s.len().saturating_mul(4));
        pos.saturating_add(col).saturating_add(sz)
    }
}

/// View-dependent refinement delta returned by [`PointBatchSource::refine_for_view`].
#[derive(Debug, Default)]
pub struct PointRefinement {
    pub added: Vec<PointBatch>,
    pub evicted_ids: BTreeSet<u64>,
}

/// Minimal perspective camera snapshot used by point-cloud octree culling and LOD refinement.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PointCamera {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub rows: [[f32; 3]; 3],
    pub distance: f32,
    pub fov_scale: f32,
    pub aspect: f32,
    pub near: f32,
}

impl Default for PointCamera {
    fn default() -> Self {
        let (sx, cx) = 0.25_f32.sin_cos();
        let distance = 2.5;
        let rows = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
        Self {
            eye: [0.0, sx * distance, cx * distance],
            target: [0.0; 3],
            rows,
            distance,
            fov_scale: 1.6,
            aspect: 1.0,
            near: 0.01,
        }
    }
}

impl PointCamera {
    /// Camera position in scene space.
    pub fn eye(&self) -> [f32; 3] {
        self.eye
    }

    /// Clip x and y (`-1..1`, y up) of a scene-space point, `None` behind the near plane.
    pub fn project(&self, p: [f32; 3]) -> Option<[f32; 2]> {
        let d = [
            p[0] - self.target[0],
            p[1] - self.target[1],
            p[2] - self.target[2],
        ];
        let [r0, r1, r2] = self.rows;
        let vx = r0[0] * d[0] + r0[1] * d[1] + r0[2] * d[2];
        let vy = r1[0] * d[0] + r1[1] * d[1] + r1[2] * d[2];
        let vz = r2[0] * d[0] + r2[1] * d[1] + r2[2] * d[2] - self.distance;
        let dist = -vz;
        (dist > self.near).then(|| {
            [
                vx * self.fov_scale / (self.aspect * dist),
                vy * self.fov_scale / dist,
            ]
        })
    }
}

/// Camera and scene transform for view-dependent frustum culling and LOD refinement.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PointViewQuery {
    pub camera: PointCamera,
    pub scene: SceneTransform,
    /// World size of one logical pixel per unit of distance from the camera
    /// (`2 / (FOV_SCALE * canvas height in points)`): nodes load while their points lie at
    /// least a pixel apart, so the loaded density follows the screen, not the data.
    pub pixel_at_unit_distance: f64,
}

/// How point clouds sit in the 3D scene (`points_common.wgsl` `place_point` does the same on
/// the GPU): x east, y up (elevation times `v_exag`), z south, scaled by `h_scale` around
/// `center`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SceneTransform {
    pub center: [f64; 3],
    pub h_scale: f32,
    pub v_exag: f32,
}

impl SceneTransform {
    /// Scene position of world point `p`.
    pub fn to_scene(&self, p: [f64; 3]) -> [f32; 3] {
        let rel = [0, 1, 2].map(|i| (p[i] - self.center[i]) as f32);
        [
            rel[0] * self.h_scale,
            rel[2] * self.h_scale * self.v_exag,
            -rel[1] * self.h_scale,
        ]
    }

    /// World point at scene position `s`.
    pub fn to_world(&self, s: [f32; 3]) -> [f64; 3] {
        let h = f64::from(self.h_scale).max(1e-9);
        let v = f64::from(self.v_exag).max(1e-6);
        [
            self.center[0] + f64::from(s[0]) / h,
            self.center[1] - f64::from(s[2]) / h,
            self.center[2] + f64::from(s[1]) / (h * v),
        ]
    }
}

/// Format-agnostic point batch loading interface exposed by point-cloud `BlockStore`s.
pub trait PointBatchSource: MaybeSendSync {
    /// Dataset-wide world-space `[min, max]` bounding box.
    fn point_bounds(&self) -> ([f64; 3], [f64; 3]);

    /// Total number of points in the dataset.
    fn total_points(&self) -> u64;

    /// Loads the first batches up to `budget` points: an overview to refine (COPC) or what the
    /// budget allows spread over the whole file (plain LAS/LAZ).
    fn load_initial_batches(
        &self,
        color_var: &str,
        size_var: Option<&str>,
        budget: usize,
    ) -> Result<Vec<PointBatch>, BlockStoreError>;

    /// Reloads only the colour attribute values of `batches` (those it can locate).
    fn reload_color(
        &self,
        batches: &[BatchRef],
        color_var: &str,
    ) -> Result<Vec<BatchColorUpdate>, BlockStoreError>;

    /// Reloads only the size attribute values of `batches` (those it can locate).
    fn reload_size(
        &self,
        batches: &[BatchRef],
        size_var: &str,
    ) -> Result<Vec<BatchColumnUpdate>, BlockStoreError>;

    /// View-dependent refinement (e.g. COPC octree nodes inside the camera frustum).
    /// Flat formats return an empty delta.
    fn refine_for_view(
        &self,
        _loaded_ids: &BTreeSet<u64>,
        _view: &PointViewQuery,
        _budget: usize,
        _fields: &Fields,
    ) -> Result<PointRefinement, BlockStoreError> {
        Ok(PointRefinement::default())
    }

    /// Bytes of decoded data the source may keep between uses (the app's cache size).
    fn set_cache_limit(&self, _bytes: usize) {}

    /// Bytes of decoded data the source keeps now (shown in the cache panel).
    fn cached_bytes(&self) -> usize {
        0
    }

    /// Decodes all attributes of point `local_idx` of `batch`; fast once the batch's records
    /// are cached.
    fn inspect_point(
        &self,
        batch: &BatchRef,
        local_idx: usize,
    ) -> Result<PointHoverDetails, BlockStoreError>;
}

/// Cells per side of the loaded-points density grid over the dataset's x/y extent
/// (`shaders/points_common.wgsl` `DENSITY_GRID_RES`).
pub const DENSITY_GRID_RES: usize = 256;

/// Adds `batch`'s points to the per-cell counts of `grid` (`DENSITY_GRID_RES`², row by row
/// over y), or takes them away with `remove`, over the dataset box `bbox`. The cull thins
/// points where a cell holds more than a pixel can show.
pub fn count_density(
    grid: &mut [u32],
    batch: &PointBatch,
    bbox: ([f64; 3], [f64; 3]),
    remove: bool,
) {
    let res = DENSITY_GRID_RES as f64;
    let ext = [0, 1].map(|axis| (bbox.1[axis] - bbox.0[axis]).max(1e-9));
    let cell_of = |axis: usize, pos: f32| -> usize {
        let norm = (batch.origin[axis] - bbox.0[axis] + f64::from(pos)) / ext[axis];
        // Saturating float-to-int cast: NaN and negatives land in cell 0.
        ((norm * res) as usize).min(DENSITY_GRID_RES - 1)
    };
    for p in batch.positions.as_chunks::<3>().0 {
        let idx = cell_of(1, p[1]) * DENSITY_GRID_RES + cell_of(0, p[0]);
        if let Some(c) = grid.get_mut(idx) {
            *c = if remove {
                c.saturating_sub(1)
            } else {
                c.saturating_add(1)
            };
        }
    }
}

/// `(low_frac, high_frac)` percentiles of the finite values of `columns`, from an even sample
/// of at most 65 536 of their `total` values (a few milliseconds for tens of millions). A
/// range of one value widens to the next float above it, so it never divides by zero.
pub fn compute_percentile_range<'a>(
    columns: impl Iterator<Item = &'a [f32]>,
    total: usize,
    low_frac: f32,
    high_frac: f32,
) -> Option<(f32, f32)> {
    const MAX_SAMPLES: usize = 65_536;
    let stride = (total / MAX_SAMPLES).max(1);
    let mut sample = Vec::with_capacity(total.min(MAX_SAMPLES));
    for column in columns {
        sample.extend(column.iter().step_by(stride).filter(|v| v.is_finite()));
    }
    if sample.is_empty() {
        return None;
    }
    sample.sort_by(f32::total_cmp);
    let last = sample.len() - 1;
    let at = |frac: f32| {
        // Saturating float-to-int cast of a value within `0..=last`.
        let i = ((last as f32) * frac.clamp(0.0, 1.0)).round() as usize;
        sample.get(i.min(last)).copied()
    };
    let (lo, hi) = (at(low_frac)?, at(high_frac)?);
    Some((lo, if hi > lo { hi } else { lo.next_up() }))
}
