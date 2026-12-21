//! Shared GPU uniform structs, buffer/bind-group helpers, viewport clamping, and unit geometry meshes.

mod bind_groups;
mod buffers;
mod geometry;
mod uniforms;
mod viewport;

pub use crate::utils::math::calculate_3d_depth;
pub use bind_groups::{
    bgl_entry, create_plot_with_coords_bind_group, create_plot_with_coords_bind_group_layout,
    create_uniform_storage_bind_group, create_uniform_storage_bind_group_layout,
    default_depth_stencil_state,
};
pub use buffers::{
    buffer_range_bytes, create_storage_buffer, create_uniform_buffer, safe_write_buffer,
    safe_write_buffer_range,
};
pub use geometry::{build_unit_cube_mesh, build_unit_quad_mesh};
pub use octant_data::{
    MAX_SLICE_BUFFER_BYTES as MAX_GPU_STORAGE_BUFFER_BYTES,
    MAX_SLICE_BUFFER_ELEMENTS as MAX_GPU_STORAGE_BUFFER_ELEMENTS,
};
pub use uniforms::{Mesh3DUniformParams, Mesh3DUniforms, MeshVertex3D, PlotColorParams};
pub use viewport::{compute_aspect_ratio, setup_viewport_and_scissor};
