//! GPU resources of `PointsRenderer`: per-batch buffers and bind groups, and the cull pass that
//! keeps only the points on screen (frustum, slice box, colour range, sub-pixel density) and
//! draws them through an indirect draw.

use wgpu::util::DeviceExt;

use crate::data::points::DENSITY_GRID_RES;

use super::points_batch::GpuPointBatch;

pub const POINTS_CULL_WGSL: &str = crate::assemble_plot_shader!(concat!(
    include_str!("shaders/points_common.wgsl"),
    "\n",
    include_str!("shaders/points_cull.wgsl")
));

/// Threads per cull workgroup (`points_cull.wgsl` `CULL_WORKGROUP`).
const CULL_WORKGROUP: u32 = 256;
/// Most workgroups per dispatch dimension WebGPU guarantees.
const MAX_GROUPS_PER_DIM: u32 = 65_535;
/// Indirect draw args before the cull pass counts instances: 6 vertices (one quad) each.
pub(super) const RESET_ARGS: [u32; 4] = [6, 0, 0, 0];

/// Layouts, the cull pipeline and the buffers every batch shares.
pub(super) struct PointsGpu {
    pub draw_layout: wgpu::BindGroupLayout,
    pub(super) cull_layout: wgpu::BindGroupLayout,
    cull_pipeline: wgpu::ComputePipeline,
    pub(super) dummy_size_buffer: wgpu::Buffer,
    /// Loaded points per cell (`DENSITY_GRID_RES`² `u32`), written by `set_density`.
    pub density_buffer: wgpu::Buffer,
    pub(super) pick: super::points_pick::PickGpu,
}

/// Dispatches one thread per point of a batch of `point_count` (`CULL_WORKGROUP` per group,
/// spread over y past the per-dimension limit).
pub(super) fn dispatch_points(pass: &mut wgpu::ComputePass<'_>, point_count: u32) {
    let groups = point_count.div_ceil(CULL_WORKGROUP);
    if groups == 0 {
        return;
    }
    let x = groups.min(MAX_GROUPS_PER_DIM);
    pass.dispatch_workgroups(x, groups.div_ceil(x), 1);
}

/// A bind group layout of buffers, binding `i` being `entries[i]`.
pub(super) fn buffer_layout(
    device: &wgpu::Device,
    label: &str,
    entries: &[(wgpu::ShaderStages, wgpu::BufferBindingType)],
) -> wgpu::BindGroupLayout {
    let entries: Vec<wgpu::BindGroupLayoutEntry> = (0u32..)
        .zip(entries)
        .map(|(binding, &(visibility, ty))| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    })
}

/// Group 0 of the draw: the uniforms, then the five read-only buffers (`points_common.wgsl`,
/// `points.wgsl`).
fn draw_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    use wgpu::BufferBindingType::{Storage, Uniform};
    use wgpu::ShaderStages as S;
    let read = (S::VERTEX, Storage { read_only: true });
    let entries = [(S::VERTEX_FRAGMENT, Uniform), read, read, read, read, read];
    buffer_layout(device, "Points Bind Group Layout", &entries)
}

/// Group 0 of the cull: the draw's, with the kept indices and the draw args writable.
fn cull_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    use wgpu::BufferBindingType::{Storage, Uniform};
    let c = wgpu::ShaderStages::COMPUTE;
    let read = (c, Storage { read_only: true });
    let write = (c, Storage { read_only: false });
    let entries = [(c, Uniform), read, read, read, read, write, write];
    buffer_layout(device, "Points Cull Layout", &entries)
}

impl PointsGpu {
    pub fn new(device: &wgpu::Device) -> Self {
        let draw_layout = draw_layout(device);
        let cull_layout = cull_layout(device);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Points Cull Shader"),
            source: wgpu::ShaderSource::Wgsl(POINTS_CULL_WGSL.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Points Cull Pipeline Layout"),
            bind_group_layouts: &[Some(&cull_layout)],
            immediate_size: 0,
        });
        let cull_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Points Cull Pipeline"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let storage = |label, contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage: wgpu::BufferUsages::STORAGE | usage,
            })
        };
        let cells = vec![0u32; DENSITY_GRID_RES * DENSITY_GRID_RES];
        Self {
            draw_layout,
            cull_layout,
            cull_pipeline,
            dummy_size_buffer: storage(
                "Points Dummy Size Buffer",
                bytemuck::cast_slice(&[1.0f32]),
                wgpu::BufferUsages::empty(),
            ),
            density_buffer: storage(
                "Points Density Grid",
                bytemuck::cast_slice(&cells),
                wgpu::BufferUsages::COPY_DST,
            ),
            pick: super::points_pick::PickGpu::new(device),
        }
    }

    /// Records the cull pass of every batch: resets its draw count, then keeps its points
    /// that land on screen.
    pub fn cull(&self, encoder: &mut wgpu::CommandEncoder, batches: &[GpuPointBatch]) {
        for batch in batches {
            // The instance count only: the cull counts it up again.
            encoder.clear_buffer(&batch.buffers.args, 4, Some(4));
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Points Cull"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.cull_pipeline);
        for batch in batches {
            pass.set_bind_group(0, &batch.cull_bind_group, &[]);
            dispatch_points(&mut pass, batch.point_count);
        }
    }
}
