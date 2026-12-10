//! The points cull pass keeps only the points the frame shows, and the pick pass finds the
//! drawn one under the cursor. Skipped without a GPU.

use std::sync::Arc;

use super::PointsUniformParams;
use super::points::{PointPick, PointsRenderer};
use crate::data::points::PointBatch;

/// Reads `buffer` back from the GPU as `u32`s.
fn read_back(device: &wgpu::Device, queue: &wgpu::Queue, buffer: &wgpu::Buffer) -> Vec<u32> {
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: buffer.size(),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, buffer.size());
    queue.submit([encoder.finish()]);
    staging.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).ok();
    let bytes = staging.slice(..).get_mapped_range().expect("mapped");
    bytemuck::cast_slice(&bytes).to_vec()
}

/// A 100 x 100 x 10 m dataset seen from the default camera.
fn params() -> PointsUniformParams {
    let camera = super::camera::OrbitCamera::default();
    PointsUniformParams {
        color: super::common::PlotColorParams::default(), // range 0..100, no clip colours
        camera: camera.uniform(),
        slice: super::slice::SliceUniform::OFF,
        scene: crate::data::points::SceneTransform {
            center: [50.0, 50.0, 5.0],
            h_scale: 0.02,
            v_exag: 1.0,
        },
        dataset_extent: [100.0, 100.0, 10.0],
        point_size: 1.0,
        has_size_attr: false,
        size_range: [0.0, 1.0],
        size_factor_range: [1.0, 1.0],
        viewport_px: [800.0, 800.0],
        points_per_pixel: 1.0,
    }
}

#[test]
fn cull_keeps_points_in_view_and_in_range() {
    let Some((device, queue)) = super::test_gpu::device() else {
        eprintln!("SKIPPED cull_keeps_points_in_view_and_in_range: no GPU device");
        return;
    };
    let renderer = PointsRenderer::new(&device, wgpu::TextureFormat::Rgba8Unorm);
    // 0: centre; 1: 5 km west, off screen; 2: in view but above the colour range; 3: 10 m east.
    let batch = PointBatch {
        id: 7,
        origin: [0.0; 3],
        positions: Arc::from([
            50.0f32, 50.0, 5.0, -5000.0, 50.0, 5.0, 40.0, 50.0, 5.0, 60.0, 50.0, 5.0,
        ]),
        color: Arc::from([10.0f32, 10.0, 500.0, 10.0]),
        size: None,
        bounds: ([-5000.0, 50.0, 5.0], [60.0, 50.0, 5.0]),
        value_origin: None,
        locator: None,
    };
    renderer.set_batches(&device, std::slice::from_ref(&batch));
    renderer.update_uniforms(&queue, &params());
    let mut encoder = device.create_command_encoder(&Default::default());
    renderer.cull(&mut encoder, 1);
    queue.submit([encoder.finish()]);

    let guard = renderer.batches.read().unwrap_or_else(|p| p.into_inner());
    let gpu = &guard[0];
    assert_eq!(
        read_back(&device, &queue, &gpu.buffers.args),
        vec![6, 2, 0, 0]
    );
    let mut kept = read_back(&device, &queue, &gpu.buffers.visible)[..2].to_vec();
    kept.sort_unstable();
    assert_eq!(kept, vec![0, 3]);
    drop(guard);

    let frame = || {
        let mut encoder = device.create_command_encoder(&Default::default());
        renderer.cull(&mut encoder, 1);
        renderer.pick(&queue, &mut encoder, 1);
        queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely()).ok();
    };

    // The pick: recorded on one frame, mapped on the next, read on the one after.
    let pick_at = |cursor_px: [f32; 2]| {
        renderer.request_pick(cursor_px, 4.0);
        frame();
        frame();
        frame();
        renderer.picked()
    };
    // Point 0 is the dataset's centre, which the default camera looks at.
    let centre = [400.0, 400.0];
    let hit = Some(PointPick {
        cursor_px: centre,
        hit: Some((7, 0)),
    });
    assert_eq!(pick_at(centre), hit);
    let corner = [5.0, 5.0];
    let miss = Some(PointPick {
        cursor_px: corner,
        hit: None,
    });
    assert_eq!(pick_at(corner), miss);
}
