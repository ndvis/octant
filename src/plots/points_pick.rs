//! GPU picking for `PointsRenderer`: the hover asks for the point under the cursor
//! (`request_pick`), a compute pass over the points the cull kept finds the front-most one
//! covering it (`points_pick.wgsl`), and its answer is read back a frame or two later
//! (`picked`), never waiting on the GPU.

use std::sync::atomic::Ordering;
use wgpu::util::DeviceExt;

use super::camera::CameraUniform;
use super::points::PointsRenderer;
use super::points_batch::GpuPointBatch;
use super::points_gpu::{buffer_layout, dispatch_points};
use super::points_readback::Readback;
pub use super::points_types::{PickParams, PointPick};

pub const POINTS_PICK_WGSL: &str = crate::assemble_plot_shader!(concat!(
    include_str!("shaders/points_common.wgsl"),
    "\n",
    include_str!("shaders/points_pick.wgsl")
));

/// `PickResult` before a pick: no depth, batch or point yet.
const RESET: [u32; 4] = [u32::MAX, u32::MAX, u32::MAX, 0];
const RESULT_BYTES: u64 = 16;

/// The pick pipelines and the buffers every batch's pick group shares.
pub(super) struct PickGpu {
    pub layout: wgpu::BindGroupLayout,
    /// `pick_depth`, `pick_batch`, `pick_point`, run in that order.
    pipelines: [wgpu::ComputePipeline; 3],
    pub params: wgpu::Buffer,
    pub result: wgpu::Buffer,
    /// `result` is copied here to read back (one pick in flight at a time).
    staging: wgpu::Buffer,
}

impl PickGpu {
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = pick_layout(device);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Points Pick Shader"),
            source: wgpu::ShaderSource::Wgsl(POINTS_PICK_WGSL.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Points Pick Pipeline Layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry_point| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Points Pick Pipeline"),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry_point),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let init = |label, contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage: usage | wgpu::BufferUsages::COPY_DST,
            })
        };
        let zero: PickParams = bytemuck::Zeroable::zeroed();
        Self {
            layout,
            pipelines: [
                pipeline("pick_depth"),
                pipeline("pick_batch"),
                pipeline("pick_point"),
            ],
            params: init(
                "Points Pick Params",
                bytemuck::bytes_of(&zero),
                wgpu::BufferUsages::UNIFORM,
            ),
            result: init(
                "Points Pick Result",
                bytemuck::cast_slice(&RESET),
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            ),
            staging: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Points Pick Read-back"),
                size: RESULT_BYTES,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }

    /// Records the three pick dispatches over every batch's kept points, then copies the
    /// result into the staging buffer, returned (a handle to it) to read back.
    fn record(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        (params, batches): (&PickParams, &[GpuPointBatch]),
    ) -> wgpu::Buffer {
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(params));
        queue.write_buffer(&self.result, 0, bytemuck::cast_slice(&RESET));
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Points Pick"),
                timestamp_writes: None,
            });
            // Each dispatch sees the previous one's writes (one usage scope per dispatch).
            for pipeline in &self.pipelines {
                pass.set_pipeline(pipeline);
                for batch in batches {
                    pass.set_bind_group(0, &batch.pick_bind_group, &[]);
                    dispatch_points(&mut pass, batch.point_count);
                }
            }
        }
        encoder.copy_buffer_to_buffer(&self.result, 0, &self.staging, 0, RESULT_BYTES);
        self.staging.clone()
    }
}

/// Group 0 of the pick: the cull's buffers read-only, then its parameters and result.
fn pick_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    use wgpu::BufferBindingType::{Storage, Uniform};
    let c = wgpu::ShaderStages::COMPUTE;
    let read = (c, Storage { read_only: true });
    let entries = [
        (c, Uniform),
        read,
        read,
        read,
        read,
        read,
        read,
        (c, Uniform),
        (c, Storage { read_only: false }),
    ];
    buffer_layout(device, "Points Pick Layout", &entries)
}

/// The hover's request, the pick in flight and the last answer.
#[derive(Default)]
pub(super) struct PickState {
    request: Option<PickParams>,
    /// The request and frame key the last recorded pick was for.
    ran_for: Option<(PickParams, u64)>,
    readback: Readback,
    /// The cursor of the pick being read back.
    in_flight: Option<[f32; 2]>,
    /// The batch ids (by renderer index) of the pick being read back (reused).
    ids: Vec<u64>,
    last: Option<PointPick>,
    /// The hover's camera (`pick_pending`), and what it was when the last pick was recorded.
    camera: Option<CameraUniform>,
    picked_camera: Option<CameraUniform>,
}

impl PickState {
    fn poll(&mut self) {
        let words = self.readback.poll(|b| -> [u32; 4] {
            bytemuck::pod_read_unaligned(b.get(..16).unwrap_or(&[0xff; 16]))
        });
        let Some(words) = words else {
            // A read-back that ended without an answer (its map failed): pick again.
            if !self.readback.busy() && self.in_flight.take().is_some() {
                self.ran_for = None;
            }
            return;
        };
        let Some(cursor_px) = self.in_flight.take() else {
            return;
        };
        let [depth, batch, point, _] = words;
        // Depth 0 is never a hit (points lie past the near plane): the frame that recorded
        // the copy was dropped unsubmitted, so the buffer holds zeros. Pick again.
        if depth == 0 {
            self.ran_for = None;
            return;
        }
        let hit = usize::try_from(batch)
            .ok()
            .and_then(|i| self.ids.get(i))
            .filter(|_| point != u32::MAX)
            .map(|&id| (id, point));
        self.last = Some(PointPick { cursor_px, hit });
    }
}

impl PointsRenderer {
    /// Asks for the point under `cursor_px` (physical pixels from the plot's top-left);
    /// points count as under it within `min_radius_px` of their centre at least.
    pub fn request_pick(&self, cursor_px: [f32; 2], min_radius_px: f32) {
        let mut state = self.pick.lock().unwrap_or_else(|p| p.into_inner());
        state.request = Some(PickParams {
            cursor_px,
            min_radius_px,
            _pad: 0.0,
        });
    }

    /// Whether the last request is not answered yet for the hover's `camera` and the last
    /// frame drawn: the hover repaints until it is, so a still cursor follows the camera.
    pub fn pick_pending(&self, camera: CameraUniform) -> bool {
        let mut state = self.pick.lock().unwrap_or_else(|p| p.into_inner());
        state.camera = Some(camera);
        let key = self.culled_key.load(Ordering::Relaxed);
        state.in_flight.is_some()
            || state.picked_camera != state.camera
            || state.request.map(|r| (r, key)) != state.ran_for
    }

    /// The last finished pick (a frame or two behind the request).
    pub fn picked(&self) -> Option<PointPick> {
        self.pick.lock().unwrap_or_else(|p| p.into_inner()).last
    }

    /// After the cull: reads back an earlier pick, and runs one when the request or the
    /// frame changed since the last and none is in flight.
    pub(super) fn pick(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, key: u64) {
        let mut state = self.pick.lock().unwrap_or_else(|p| p.into_inner());
        state.poll();
        // shortcut: the last request stays after the cursor leaves, so a camera change
        // still re-picks once (a cheap pass); clear it on hover exit if that ever shows.
        let Some(request) = state.request else {
            return;
        };
        if state.readback.busy() {
            return;
        }
        if state.ran_for == Some((request, key)) {
            // The answer is current for this frame, whatever camera the hover passed.
            state.picked_camera = state.camera;
            return;
        }
        let guard = self.batches.read().unwrap_or_else(|p| p.into_inner());
        let staging = self.gpu.pick.record(queue, encoder, (&request, &guard));
        state.in_flight = Some(request.cursor_px);
        state.ids.clear();
        state.ids.extend(guard.iter().map(|b| b.id));
        state.readback.start(staging);
        state.ran_for = Some((request, key));
        state.picked_camera = state.camera;
    }
}
