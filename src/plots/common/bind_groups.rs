//! Standard plot bind group layouts, bind groups, and depth-stencil state helpers.

/// A read-only storage buffer binding.
const STORAGE: wgpu::BufferBindingType = wgpu::BufferBindingType::Storage { read_only: true };

/// Creates a standard plot bind group layout with binding 0 (Uniform) and binding 1 (Storage).
pub fn create_uniform_storage_bind_group_layout(
    device: &wgpu::Device,
    label: &str,
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[
            bgl_entry(0, visibility, wgpu::BufferBindingType::Uniform),
            bgl_entry(1, visibility, STORAGE),
        ],
    })
}

/// Creates a standard plot bind group matching the layout with uniform and storage buffers.
pub fn create_uniform_storage_bind_group(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    uniform_buffer: &wgpu::Buffer,
    storage_buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: storage_buffer.as_entire_binding(),
            },
        ],
    })
}

/// Creates a standard 4-binding plot layout (0: Uniform, 1: Data Storage, 2: Coord X, 3: Coord Y).
pub fn create_plot_with_coords_bind_group_layout(
    device: &wgpu::Device,
    label: &str,
    uniform_data_visibility: wgpu::ShaderStages,
    coords_visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[
            bgl_entry(0, uniform_data_visibility, wgpu::BufferBindingType::Uniform),
            bgl_entry(1, uniform_data_visibility, STORAGE),
            bgl_entry(2, coords_visibility, STORAGE),
            bgl_entry(3, coords_visibility, STORAGE),
        ],
    })
}

/// Creates a standard 4-binding plot bind group (Uniform, Data, Coord X, Coord Y).
pub fn create_plot_with_coords_bind_group(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    uniform_buffer: &wgpu::Buffer,
    data_buffer: &wgpu::Buffer,
    coord_x_buffer: &wgpu::Buffer,
    coord_y_buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: data_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: coord_x_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: coord_y_buffer.as_entire_binding(),
            },
        ],
    })
}

/// A buffer entry of a bind group layout, without dynamic offset or
/// minimum size.
pub fn bgl_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
    ty: wgpu::BufferBindingType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// Helper to create a standard DepthStencilState with Depth32Float format.
pub fn default_depth_stencil_state(
    depth_write_enabled: bool,
    depth_compare: wgpu::CompareFunction,
) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: wgpu::TextureFormat::Depth32Float,
        depth_write_enabled: Some(depth_write_enabled),
        depth_compare: Some(depth_compare),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    }
}
