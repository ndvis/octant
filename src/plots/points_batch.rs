//! One `PointBatch` on the GPU: its buffers and its draw and cull bind groups.

use wgpu::util::DeviceExt;

use crate::data::points::PointBatch;

use super::points_gpu::{PointsGpu, RESET_ARGS};
use super::points_types::PointsUniforms;

/// A batch's buffers, in binding order.
pub(super) struct PointBatchBuffers {
    pub uniform: wgpu::Buffer,
    pub position: wgpu::Buffer,
    pub value: wgpu::Buffer,
    pub size: Option<wgpu::Buffer>,
    /// Indices of the points the cull pass kept.
    pub visible: wgpu::Buffer,
    /// `DrawIndirectArgs`: 6 vertices, one instance per kept point.
    pub args: wgpu::Buffer,
}

pub(super) struct GpuPointBatch {
    pub id: u64,
    pub origin: [f64; 3],
    pub point_count: u32,
    pub buffers: PointBatchBuffers,
    pub bind_group: wgpu::BindGroup,
    pub cull_bind_group: wgpu::BindGroup,
    pub pick_bind_group: wgpu::BindGroup,
}

impl PointsGpu {
    pub fn build_batch(&self, device: &wgpu::Device, batch: &PointBatch) -> GpuPointBatch {
        let point_count = u32::try_from(batch.point_count()).unwrap_or(u32::MAX);
        let buffers = buffers(device, batch, point_count);
        let [bind_group, cull_bind_group, pick_bind_group] = self.groups(device, &buffers);
        GpuPointBatch {
            id: batch.id,
            origin: batch.origin,
            point_count,
            buffers,
            bind_group,
            cull_bind_group,
            pick_bind_group,
        }
    }

    /// Rebuilds `batch`'s draw, cull and pick groups after its size buffer changed.
    pub fn rebind(&self, device: &wgpu::Device, batch: &mut GpuPointBatch) {
        [
            batch.bind_group,
            batch.cull_bind_group,
            batch.pick_bind_group,
        ] = self.groups(device, &batch.buffers);
    }

    /// The draw group (bindings 0-5), the cull group (0-6) and the pick group (all nine).
    fn groups(&self, device: &wgpu::Device, b: &PointBatchBuffers) -> [wgpu::BindGroup; 3] {
        let size = b.size.as_ref().unwrap_or(&self.dummy_size_buffer);
        let all = [
            &b.uniform,
            &b.position,
            &b.value,
            size,
            &self.density_buffer,
            &b.visible,
            &b.args,
            &self.pick.params,
            &self.pick.result,
        ];
        let group = |layout, count: usize, label| {
            let entries: Vec<wgpu::BindGroupEntry<'_>> = all[..count]
                .iter()
                .zip(0u32..)
                .map(|(buf, binding)| wgpu::BindGroupEntry {
                    binding,
                    resource: buf.as_entire_binding(),
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout,
                entries: &entries,
            })
        };
        [
            group(&self.draw_layout, 6, "Points Batch Bind Group"),
            group(&self.cull_layout, 7, "Points Batch Cull Group"),
            group(&self.pick.layout, 9, "Points Batch Pick Group"),
        ]
    }
}

fn buffers(device: &wgpu::Device, batch: &PointBatch, point_count: u32) -> PointBatchBuffers {
    use wgpu::BufferUsages as U;
    let init = |label, contents: &[u8], usage| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents,
            usage,
        })
    };
    let zero: PointsUniforms = bytemuck::Zeroable::zeroed();
    let data = U::STORAGE | U::COPY_DST;
    PointBatchBuffers {
        uniform: init(
            "Points Batch Uniforms",
            bytemuck::bytes_of(&zero),
            U::UNIFORM | U::COPY_DST,
        ),
        position: init(
            "Points Batch Positions",
            bytemuck::cast_slice(&batch.positions),
            U::STORAGE,
        ),
        value: init(
            "Points Batch Values",
            bytemuck::cast_slice(&batch.color),
            data,
        ),
        size: batch
            .size
            .as_ref()
            .map(|s| init("Points Batch Sizes", bytemuck::cast_slice(s), data)),
        visible: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Points Batch Visible"),
            size: u64::from(point_count.max(1)) * 4,
            // COPY_SRC: read back to check what the cull kept (`points_cull_tests.rs`).
            usage: U::STORAGE | U::COPY_SRC,
            mapped_at_creation: false,
        }),
        args: init(
            "Points Batch Draw Args",
            bytemuck::cast_slice(&RESET_ARGS),
            U::INDIRECT | U::COPY_SRC | data,
        ),
    }
}
