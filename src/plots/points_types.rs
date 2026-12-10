//! GPU uniform and parameter types for `PlotType::Points` (`PointsRenderer`).

use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct PointsUniforms {
    pub camera: super::camera::CameraUniform,
    pub slice: super::slice::SliceUniform,
    /// xyz = `(batch.origin - dataset_center)` in world units; w = the batch's index (pick).
    pub batch_offset: [f32; 4],
    /// xyz = dataset extent `(bbox_max - bbox_min)` in world units; w = horizontal scale `2.0 / max(dx, dy)`.
    pub extent_scale: [f32; 4],
    /// x = vertical_exaggeration, y = point_size (physical px), z = has_size_attr (0/1), w = points kept per
    /// pixel where more share one (0 keeps all).
    pub render_params: [f32; 4],
    /// x = size_min_val, y = size_max_val, z = size_factor_min, w = size_factor_max.
    pub size_params: [f32; 4],
    /// xy = viewport width and height in physical px; zw unused.
    pub viewport: [f32; 4],
    pub color: super::common::PlotColorParams,
}

/// Zero-allocation `Copy` parameter bundle passed to `PointsCallback` each frame.
#[derive(Copy, Clone, Debug)]
pub struct PointsUniformParams {
    pub color: super::common::PlotColorParams,
    pub camera: super::camera::CameraUniform,
    pub slice: super::slice::SliceUniform,
    pub scene: crate::data::points::SceneTransform,
    pub dataset_extent: [f32; 3],
    pub point_size: f32,
    pub has_size_attr: bool,
    pub size_range: [f32; 2],
    pub size_factor_range: [f32; 2],
    pub viewport_px: [f32; 2],
    /// Points kept per physical pixel where more share one (`points_cull.wgsl`).
    pub points_per_pixel: f32,
}

/// `points_pick.wgsl` `PickParams`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct PickParams {
    /// Cursor in physical pixels from the plot's top-left corner.
    pub cursor_px: [f32; 2],
    /// Smallest half width, in physical pixels, a point counts as under the cursor within.
    pub min_radius_px: f32,
    pub _pad: f32,
}

/// What a finished pick found for the cursor it was asked for: the batch id and the index
/// of the point in it, or nothing under the cursor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointPick {
    pub cursor_px: [f32; 2],
    pub hit: Option<(u64, u32)>,
}

/// Shared uniforms plus the dataset centre `batch_offset` depends on, hashed as one byte slice.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(super) struct WrittenUniforms {
    pub shared: PointsUniforms,
    pub center: [f64; 3],
    pub _pad: f64,
}
