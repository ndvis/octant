//! The point cloud placed in a display on a GPU (`point_cloud_display.rs`):
//! identity tables draw it as in its own box, and points with no place in
//! the display are dropped. Skipped (with a note) without a GPU.

use std::sync::Arc;

use super::camera::OrbitCamera;
use super::common::PlotColorParams;
use super::slice::SliceUniform;
use super::test_frame::{FORMAT, coverage, pixels, rect};
use super::{
    PointCloudCallback, PointCloudRenderer, PointCloudUniformParams, SPHERE_TABLE_NODES,
    SurfaceDisplay,
};

const N: u32 = 8;
/// The box of the test tables: 10° (or display units) either side of zero.
const BOX: [f32; 4] = [-10.0, 10.0, 10.0, -10.0];

/// A table whose node at u/v fractions (`x`, `y` from the north) holds
/// `at(x, y)` (lon, lat in radians, or display x/y).
fn table(at: impl Fn(f32, f32) -> [f32; 2]) -> [Vec<f32>; 2] {
    let n = SPHERE_TABLE_NODES;
    let last = (n - 1) as f32;
    let (a, b) = (0..n * n)
        .map(|k| at((k % n) as f32 / last, (k / n) as f32 / last))
        .map(|[a, b]| (a, b))
        .unzip();
    [a, b]
}

/// The box's own place of u/v fractions: x from west, y from north.
fn place(x: f32, y: f32) -> [f32; 2] {
    [-10.0 + 20.0 * x, 10.0 - 20.0 * y]
}

fn draw(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    points: &Arc<PointCloudRenderer>,
) -> (usize, usize) {
    let callback = PointCloudCallback {
        renderer: points.clone(),
        params: PointCloudUniformParams {
            slice: SliceUniform::OFF,
            color: PlotColorParams {
                cmax: 100.0,
                ..Default::default()
            },
            camera: OrbitCamera::default().uniform(),
            aspect_x: 1.0,
            aspect_y: 1.0,
            aspect_z: 1.0,
            point_size: 1.0,
            scale_by_value: false,
            width: N,
            height: N,
            shift_x: 0,
            shift_y: 0,
            shift_z: 0,
        },
        rect: rect(),
        transparency: Default::default(),
        channels: None,
    };
    coverage(&pixels(device, queue, &callback))
}

#[test]
fn gpu_identity_tables_place_points_as_in_their_own_box() {
    let Some((device, queue)) = super::test_gpu::device() else {
        eprintln!("SKIPPED gpu_identity_tables_place_points_as_in_their_own_box: no GPU");
        return;
    };
    let points = Arc::new(PointCloudRenderer::new(&device, FORMAT, &[50.0; 512], N, N));
    let own = draw(&device, &queue, &points);
    assert!(own.0 > 0, "the points must show");
    let lon_lat = table(|x, y| place(x, y).map(f32::to_radians));
    let plane = table(place);
    for (t, kind) in [(&lon_lat, 0), (&plane, SurfaceDisplay::PLANE)] {
        let display = SurfaceDisplay {
            kind,
            display_box: BOX,
            centre: [0.0; 2],
        };
        points.set_display(&queue, Some(([&t[0], &t[1]], display)));
        assert!(points.is_reprojected());
        assert_eq!(draw(&device, &queue, &points), own, "kind {kind}");
    }
    points.set_display(&queue, None);
    assert!(!points.is_reprojected());
    assert_eq!(draw(&device, &queue, &points), own);
}

#[test]
fn gpu_points_with_no_place_in_the_display_are_dropped() {
    let Some((device, queue)) = super::test_gpu::device() else {
        eprintln!("SKIPPED gpu_points_with_no_place_in_the_display_are_dropped: no GPU");
        return;
    };
    let points = Arc::new(PointCloudRenderer::new(&device, FORMAT, &[50.0; 512], N, N));
    let (whole, _) = draw(&device, &queue, &points);
    // The west half has no lon/lat (a latitude past the poles).
    let half = table(|x, y| {
        let [lon, lat] = place(x, y).map(f32::to_radians);
        if x < 0.5 { [lon, 1000.0] } else { [lon, lat] }
    });
    let display = SurfaceDisplay {
        kind: 0,
        display_box: BOX,
        centre: [0.0; 2],
    };
    points.set_display(&queue, Some(([&half[0], &half[1]], display)));
    let (kept, left) = draw(&device, &queue, &points);
    assert!(kept > 0 && kept < whole * 6 / 10, "kept {kept} of {whole}");
    assert!(left * 10 < kept, "west points dropped: {left} of {kept}");
}
