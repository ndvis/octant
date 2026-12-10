//! Draw calls and `egui_wgpu` paint callback for `PointsRenderer`.

use std::sync::Arc;

use super::oit::{Transparency, Variant, build_pipeline};
use super::points::PointsRenderer;
use super::points_types::{PointsUniformParams, PointsUniforms, WrittenUniforms};

impl PointsRenderer {
    /// Draws every uploaded batch's culled points: one 6-vertex quad instance per kept point,
    /// counted by the cull pass into the batch's indirect args.
    fn draw_batches(&self, pass: &mut wgpu::RenderPass<'_>) {
        let guard = self.batches.read().unwrap_or_else(|p| p.into_inner());
        for batch in guard.iter() {
            pass.set_bind_group(0, &batch.bind_group, &[]);
            pass.draw_indirect(&batch.buffers.args, 0);
        }
    }

    /// Builds the OIT pipeline variant for `PointsRenderer`.
    pub(super) fn oit_pipeline(
        &self,
        device: &wgpu::Device,
        variant: &Variant<'_>,
    ) -> wgpu::RenderPipeline {
        build_pipeline(
            device,
            &self.pipeline_layout,
            &self.shader,
            &[],
            None,
            variant,
        )
    }

    /// Writes each batch's uniforms, unless they are those written last (`written`), and
    /// records the frame signature for the frame cache.
    pub fn update_uniforms(&self, queue: &wgpu::Queue, params: &PointsUniformParams) {
        let shared = shared_uniforms(params);
        let center = params.scene.center;
        let key = WrittenUniforms {
            shared,
            center,
            _pad: 0.0,
        };
        self.inputs.uniforms_written(bytemuck::bytes_of(&key));
        let mut written = self.written.lock().unwrap_or_else(|p| p.into_inner());
        let same = written.is_some_and(|w| bytemuck::bytes_of(&w) == bytemuck::bytes_of(&key));
        if same {
            return;
        }
        *written = Some(key);
        let guard = self.batches.read().unwrap_or_else(|p| p.into_inner());
        for (index, batch) in guard.iter().enumerate() {
            let mut uniforms = shared;
            uniforms.batch_offset = [
                (batch.origin[0] - center[0]) as f32,
                (batch.origin[1] - center[1]) as f32,
                (batch.origin[2] - center[2]) as f32,
                // The batch's index, for the pick pass (exact in f32 up to 2^24 batches).
                index as f32,
            ];
            if batch.buffers.size.is_none() {
                uniforms.render_params[2] = 0.0;
            }
            queue.write_buffer(&batch.buffers.uniform, 0, bytemuck::bytes_of(&uniforms));
        }
    }
}

/// What every batch's uniforms share: all but the batch offset (and the size switch of a
/// batch without sizes).
fn shared_uniforms(params: &PointsUniformParams) -> PointsUniforms {
    let ext = params.dataset_extent;
    PointsUniforms {
        camera: params.camera,
        slice: params.slice,
        batch_offset: [0.0; 4],
        extent_scale: [ext[0], ext[1], ext[2], params.scene.h_scale],
        render_params: [
            params.scene.v_exag,
            params.point_size,
            if params.has_size_attr { 1.0 } else { 0.0 },
            params.points_per_pixel,
        ],
        size_params: [
            params.size_range[0],
            params.size_range[1],
            params.size_factor_range[0],
            params.size_factor_range[1],
        ],
        viewport: [params.viewport_px[0], params.viewport_px[1], 0.0, 0.0],
        color: params.color,
    }
}

pub struct PointsCallback {
    pub renderer: Arc<PointsRenderer>,
    pub params: PointsUniformParams,
    pub rect: egui::Rect,
    pub transparency: Transparency,
}

impl eframe::egui_wgpu::CallbackTrait for PointsCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen_descriptor: &eframe::egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut eframe::egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        super::colormap_atlas::prepare(device, queue, callback_resources);
        self.renderer.update_uniforms(queue, &self.params);
        let size = super::oit::frame_size(&self.rect, screen_descriptor.pixels_per_point);
        let renderer = &self.renderer;
        let key = renderer.inputs.key(self.transparency as u8);
        renderer.cull(encoder, key);
        renderer.pick(queue, encoder, key);
        super::frame_cache::render_frame(
            (&renderer.oit, &renderer.frame),
            device,
            encoder,
            (self.transparency, size, key),
            (super::colormap_atlas::bind_group(callback_resources), None),
            (self.pipeline(), |v| renderer.oit_pipeline(device, v)),
            |pass| renderer.draw_batches(pass),
        );
        Vec::new()
    }

    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        rpass: &mut wgpu::RenderPass<'static>,
        callback_resources: &eframe::egui_wgpu::CallbackResources,
    ) {
        if !super::common::setup_viewport_and_scissor(rpass, &self.rect, &info) {
            return;
        }
        let renderer = &self.renderer;
        super::frame_cache::paint_frame(
            (&renderer.oit, &renderer.frame),
            (self.transparency, self.pipeline()),
            rpass,
            callback_resources,
            |rpass| renderer.draw_batches(rpass),
        );
    }
}

impl PointsCallback {
    /// The pipeline drawing the points into egui's pass (or their cached frame).
    fn pipeline(&self) -> &wgpu::RenderPipeline {
        match self.transparency {
            Transparency::Oit | Transparency::NoDepthWrite => &self.renderer.transparent_pipeline,
            Transparency::Off => &self.renderer.pipeline,
        }
    }
}
