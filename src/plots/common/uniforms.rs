//! Shared POD GPU uniform structs and mesh vertex layouts.

use bytemuck::{Pod, Zeroable};

use crate::plots::camera::CameraUniform;
use crate::plots::slice::SliceUniform;

/// Standard GPU color, clipping, and range uniforms struct shared across all plots.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct PlotColorParams {
    pub colormap: u32,
    pub cmin: f32,
    pub cmax: f32,
    pub use_nan_color: u32,
    pub use_lowclip: u32,
    pub use_highclip: u32,
    pub scale_type: u32,
    pub scale_param: f32,
    pub is_categorical: u32,
    pub num_categories: u32,
    /// Non-zero samples the colormap from its end (reversed).
    pub reverse: u32,
    /// Non-zero samples the nearest LUT texel (stepped categorical maps).
    pub nearest: u32,
    /// Row drawn by colormap-only paths (per-line colors, indexed volumes) while
    /// `colormap` is `COLORMAP_RGB_COMPOSITE`.
    pub fallback_colormap: u32,
    /// Global opacity in [0, 1] multiplying colormapped colors (not the NaN
    /// or user clip colors, which carry their own alpha).
    pub opacity: f32,
    /// Atlas row of the opacity curve over the data position, or `NO_ALPHA_ROW`.
    pub alpha_row: u32,
    pub _pad: u32,
    pub nan_color: [f32; 4],
    pub lowclip_color: [f32; 4],
    pub highclip_color: [f32; 4],
}

impl Default for PlotColorParams {
    fn default() -> Self {
        Self {
            colormap: 0,
            cmin: 0.0,
            cmax: 100.0,
            use_nan_color: 0,
            use_lowclip: 0,
            use_highclip: 0,
            scale_type: 0,
            scale_param: 1.0,
            is_categorical: 0,
            num_categories: 10,
            reverse: 0,
            nearest: 0,
            fallback_colormap: 0,
            opacity: 1.0,
            alpha_row: crate::utils::colormap::NO_ALPHA_ROW,
            _pad: 0,
            nan_color: [0.0, 0.0, 0.0, 0.0],
            lowclip_color: [0.0, 0.0, 1.0, 1.0],
            highclip_color: [1.0, 0.0, 0.0, 1.0],
        }
    }
}

/// Standard 3D mesh vertex shared across Sphere and Surface heightfield renderers.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct MeshVertex3D {
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

impl MeshVertex3D {
    pub const ATTRIBS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
    ];

    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBS,
        }
    }
}

/// Standard 3D uniform buffer layout for heightfields (Sphere & Surface).
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct Mesh3DUniforms {
    pub camera: CameraUniform,
    pub slice: SliceUniform,
    pub displacement_strength: f32,
    pub mode: u32,
    pub width: u32,
    pub height: u32,
    pub coord_mode: u32,
    /// Bit 0 when heights are flipped (`utils::height::HeightScale::flip`),
    /// bit 1 when they read packed RGB composites.
    pub height_flags: u32,
    pub lon_bounds: [f32; 2],
    pub lat_bounds: [f32; 2],
    /// The color range of the layer whose values make the heights.
    pub height_range: [f32; 2],
    /// Sub-region `[u0, v0, u1, v1]` of the plotted domain this mesh covers.
    pub tile_bounds: [f32; 4],
    /// Sub-region `[u0, v0, u1, v1]` discarded from this mesh for a finer detail tile.
    pub hole_bounds: [f32; 4],
    pub color: PlotColorParams,
}

/// Parameter bundle for configuring 3D heightfield mesh renderers (zero-allocation Copy struct).
#[derive(Copy, Clone, Debug)]
pub struct Mesh3DUniformParams {
    pub color: PlotColorParams,
    pub camera: CameraUniform,
    /// The slicer's box, w as normalized heights.
    pub slice: SliceUniform,
    pub displacement_strength: f32,
    pub mode: u32,
    pub coord_mode: u32,
    pub lon_bounds: [f32; 2],
    pub lat_bounds: [f32; 2],
    pub flip_height: bool,
    /// The color range and composite flag of the layer whose values make
    /// the heights: the base layer's, also under an overlay draped on it.
    pub height_range: [f32; 2],
    pub height_composite: bool,
    /// Sub-region `[u0, v0, u1, v1]` of the plotted domain this mesh covers.
    pub tile_bounds: [f32; 4],
    /// Sub-region `[u0, v0, u1, v1]` discarded from this mesh for a finer detail tile.
    pub hole_bounds: [f32; 4],
}
