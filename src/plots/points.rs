//! Scattered 3D point cloud GPU renderer (`PlotType::Points`).
//!
//! Each [`PointBatch`] owns its own storage buffers (positions, colour values, optional size values)
//! and uniform buffer so batches load, update attributes independently, and drop one by one without
//! nearing per-buffer device limits. A compute pass (`points_gpu.rs`) keeps only the points on
//! screen, and each batch draws those through an indirect draw; another (`points_pick.rs`)
//! finds the drawn point under the hover's cursor.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};

use wgpu::util::DeviceExt;

use crate::data::points::{BatchColumnUpdate, PointBatch};

use super::frame_cache::FrameSlot;
use super::oit::{FrameInputs, OitSlot};
use super::points_batch::GpuPointBatch;
use super::points_gpu::PointsGpu;
pub use super::points_pick::PointPick;
use super::points_types::WrittenUniforms;

/// Storage buffers `PointsRenderer` binds in one shader stage (`points_pick.wgsl`: 6 read, 1 write).
const REQUIRED_STORAGE_BUFFERS: u32 = 7;

pub const POINTS_WGSL: &str = crate::assemble_plot_shader!(concat!(
    include_str!("shaders/points_common.wgsl"),
    "\n",
    include_str!("shaders/points.wgsl")
));

/// Multi-batch GPU renderer for `PlotType::Points`.
pub struct PointsRenderer {
    pub(super) pipeline: wgpu::RenderPipeline,
    /// Translucent colours: no depth writes, so no point hides the ones behind it.
    pub(super) transparent_pipeline: wgpu::RenderPipeline,
    pub(super) pipeline_layout: wgpu::PipelineLayout,
    pub(super) shader: wgpu::ShaderModule,
    pub(super) gpu: PointsGpu,
    pub(super) batches: RwLock<Vec<GpuPointBatch>>,
    /// Frame key the cull pass last ran for (`u64::MAX`: never).
    pub(super) culled_key: AtomicU64,
    /// The uniforms every batch shares and the dataset centre, as last written (`update_uniforms`).
    pub(super) written: Mutex<Option<WrittenUniforms>>,
    pub(super) pick: Mutex<super::points_pick::PickState>,
    pub oit: OitSlot,
    pub frame: FrameSlot,
    pub inputs: FrameInputs,
}

impl PointsRenderer {
    /// Whether `adapter` and `device` can run `PointsRenderer` (compute culling/picking,
    /// indirect draw, vertex storage reads, and 7 storage buffers in one stage — WebGL2 and
    /// downlevel GL ES 3.0/3.1 adapters cannot).
    pub fn supported(adapter: &wgpu::Adapter, device: &wgpu::Device) -> bool {
        let flags = adapter.get_downlevel_capabilities().flags;
        let needed = wgpu::DownlevelFlags::COMPUTE_SHADERS
            | wgpu::DownlevelFlags::INDIRECT_EXECUTION
            | wgpu::DownlevelFlags::VERTEX_STORAGE;
        flags.contains(needed)
            && device.limits().max_storage_buffers_per_shader_stage >= REQUIRED_STORAGE_BUFFERS
    }

    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Points Shader"),
            source: wgpu::ShaderSource::Wgsl(POINTS_WGSL.into()),
        });
        let gpu = PointsGpu::new(device);
        let atlas_layout = super::colormap_atlas::bind_group_layout(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Points Pipeline Layout"),
            bind_group_layouts: &[Some(&gpu.draw_layout), Some(&atlas_layout)],
            immediate_size: 0,
        });
        let target = super::oit::egui_target(target_format);
        let pipeline = |label, depth_write| {
            let variant = super::oit::Variant::egui(label, &target, depth_write);
            super::oit::build_pipeline(device, &pipeline_layout, &shader, &[], None, &variant)
        };
        Self {
            pipeline: pipeline("Points Render Pipeline", true),
            transparent_pipeline: pipeline("Points Transparent Render Pipeline", false),
            pipeline_layout,
            shader,
            gpu,
            batches: RwLock::new(Vec::new()),
            culled_key: AtomicU64::new(u64::MAX),
            written: Mutex::default(),
            pick: Mutex::default(),
            oit: OitSlot::new(target_format),
            frame: FrameSlot::new(target_format),
            inputs: FrameInputs::default(),
        }
    }

    /// The batches changed: uniforms are written again and frames drawn again.
    fn batches_changed(&self) {
        *self.written.lock().unwrap_or_else(|p| p.into_inner()) = None;
        self.inputs.data_changed();
    }

    /// Whether any batch is uploaded.
    pub fn has_batches(&self) -> bool {
        !self
            .batches
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty()
    }

    /// Replaces all uploaded batches with `batches`.
    pub fn set_batches(&self, device: &wgpu::Device, batches: &[PointBatch]) {
        let gpu_batches: Vec<GpuPointBatch> = batches
            .iter()
            .filter(|b| fits(b))
            .map(|b| self.gpu.build_batch(device, b))
            .collect();
        *self.batches.write().unwrap_or_else(|p| p.into_inner()) = gpu_batches;
        self.batches_changed();
    }

    /// Appends newly loaded batches and drops any batches whose id is in `evicted_ids`.
    pub fn apply_delta(
        &self,
        device: &wgpu::Device,
        added: &[PointBatch],
        evicted_ids: &BTreeSet<u64>,
    ) {
        let mut guard = self.batches.write().unwrap_or_else(|p| p.into_inner());
        if !evicted_ids.is_empty() {
            guard.retain(|b| !evicted_ids.contains(&b.id));
        }
        let uploaded: BTreeSet<u64> = guard.iter().map(|g| g.id).collect();
        for batch in added {
            if fits(batch) && !uploaded.contains(&batch.id) {
                guard.push(self.gpu.build_batch(device, batch));
            }
        }
        drop(guard);
        self.batches_changed();
    }

    /// Uploads the loaded-points density grid (`data/points.rs` `count_density`).
    pub fn set_density(&self, queue: &wgpu::Queue, cells: &[u32]) {
        super::common::safe_write_buffer(
            queue,
            &self.gpu.density_buffer,
            cells,
            "Points density grid",
        );
        self.inputs.data_changed();
    }

    /// Updates only the colour value buffers in place (positions remain untouched on GPU).
    pub fn update_colors(&self, queue: &wgpu::Queue, updates: &[BatchColumnUpdate]) {
        let guard = self.batches.read().unwrap_or_else(|p| p.into_inner());
        let index: HashMap<u64, usize> = guard.iter().enumerate().map(|(i, b)| (b.id, i)).collect();
        for (id, vals) in updates {
            if let Some(batch) = index.get(id).and_then(|&i| guard.get(i)) {
                super::common::safe_write_buffer(
                    queue,
                    &batch.buffers.value,
                    vals,
                    "Points color values",
                );
            }
        }
        self.inputs.data_changed();
    }

    /// Updates or clears the optional per-point size buffers (rebuilding only bind groups).
    pub fn update_sizes(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        updates: Option<&[BatchColumnUpdate]>,
    ) {
        let by_id: HashMap<u64, &[f32]> = (updates.unwrap_or_default().iter())
            .map(|(id, vals)| (*id, &vals[..]))
            .collect();
        let mut guard = self.batches.write().unwrap_or_else(|p| p.into_inner());
        for batch in guard.iter_mut() {
            match by_id.get(&batch.id) {
                Some(vals) if !vals.is_empty() => {
                    let bytes: &[u8] = bytemuck::cast_slice(vals);
                    let recreate = batch
                        .buffers
                        .size
                        .as_ref()
                        .is_none_or(|buf| buf.size() < bytes.len() as u64);
                    if recreate {
                        batch.buffers.size = Some(device.create_buffer_init(
                            &wgpu::util::BufferInitDescriptor {
                                label: Some("Points Size Buffer"),
                                contents: bytes,
                                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                            },
                        ));
                        self.gpu.rebind(device, batch);
                    } else if let Some(buf) = &batch.buffers.size {
                        super::common::safe_write_buffer(queue, buf, bytes, "Points size values");
                    }
                }
                _ => {
                    if batch.buffers.size.take().is_some() {
                        self.gpu.rebind(device, batch);
                    }
                }
            }
        }
        drop(guard);
        self.batches_changed();
    }

    /// Runs the cull pass unless it already ran for the frame `key` (same uniforms and data).
    pub(super) fn cull(&self, encoder: &mut wgpu::CommandEncoder, key: u64) {
        if self.culled_key.swap(key, Ordering::Relaxed) == key {
            return;
        }
        let guard = self.batches.read().unwrap_or_else(|p| p.into_inner());
        self.gpu.cull(encoder, &guard);
    }
}

/// Whether `batch` has points and its largest buffer (positions) fits one storage buffer
/// (`plots::limits`); a batch that does not is left out, with a notice.
fn fits(batch: &PointBatch) -> bool {
    let bytes = std::mem::size_of_val(&batch.positions[..]);
    let limit = super::limits::max_storage_bytes();
    if bytes > limit {
        crate::data::notice::report(
            crate::data::notice::Severity::Warning,
            crate::i18n::tr(crate::i18n::NoticesKey::PointBatchTooLarge),
            crate::i18n::filled(
                crate::i18n::tr(crate::i18n::NoticesKey::PointBatchTooLargeDetail),
                &[&batch.point_count(), &(limit / (1024 * 1024))],
            ),
        );
    }
    batch.point_count() > 0 && bytes <= limit
}
