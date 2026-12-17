//! GPU tests of a volume (dense or bricked, synthetic data) drawn in a
//! display (`display_table.rs`, `shaders/volume/reproject.wgsl`). Skipped
//! (with a note) when no adapter is available.

use super::bricked_gpu_tests::bricked;
use super::gpu_render::{gpu, params, renderer_n};
use super::gpu_tests::{N, blob, max_diff, mean_alpha, render};
use crate::plots::{HeatmapTable, QuadDisplay};
use crate::utils::colormap::registry;

/// Nodes per side of the test tables.
const NODES: u32 = 17;

/// A table over the box itself whose node at box fractions `(x, y)` (y from
/// the top) holds `at(x, y)`, cells flagged where `flag` says.
fn table(at: impl Fn(f32, f32) -> [f32; 2], flag: impl Fn(u32) -> bool) -> (Vec<f32>, Vec<f32>) {
    let last = (NODES - 1) as f32;
    let (u, mut v): (Vec<f32>, Vec<f32>) = (0..NODES * NODES)
        .map(|k| at((k % NODES) as f32 / last, (k / NODES) as f32 / last))
        .map(|[u, v]| (u, v))
        .unzip();
    let cells = (0..(NODES - 1) * (NODES - 1)).map(|c| f32::from(u8::from(flag(c % (NODES - 1)))));
    v.extend(cells);
    (u, v)
}

fn heatmap_table<'a>((u, v): &'a (Vec<f32>, Vec<f32>)) -> HeatmapTable<'a> {
    HeatmapTable {
        nx: NODES,
        ny: NODES,
        u,
        v,
        display: QuadDisplay::default(),
    }
}

#[test]
fn gpu_an_identity_table_draws_as_the_data_s_own_box() {
    let _registry = registry::test_lock();
    let Some((device, queue, hardware)) = gpu() else {
        eprintln!("SKIPPED gpu_an_identity_table_draws_as_the_data_s_own_box: no GPU adapter");
        return;
    };
    let data = blob();
    let identity = table(|x, y| [x, y], |_| false);
    for algorithm in [0, 3] {
        let p = params(algorithm, 1.0, 0);
        let r = renderer_n(&device, &queue, &data, N, hardware);
        let own = render(&device, &queue, &r, &p);
        r.sync_display_table(&device, &queue, Some(&heatmap_table(&identity)));
        assert!(r.is_reprojected());
        let shown = render(&device, &queue, &r, &p);
        assert!(
            mean_alpha(&own) > 0.05,
            "mode {algorithm}: the box must show"
        );
        assert!(
            max_diff(&own, &shown) <= 3,
            "mode {algorithm} differs through the table"
        );
    }
}

#[test]
fn gpu_off_the_data_draws_nothing_not_the_nan_color() {
    let _registry = registry::test_lock();
    let Some((device, queue, hardware)) = gpu() else {
        eprintln!("SKIPPED gpu_off_the_data_draws_nothing_not_the_nan_color: no GPU adapter");
        return;
    };
    let full = vec![0.6f32; N * N * N];
    // The box's west half has no data; the cell across the edge reads its nearest node.
    let half = table(
        |x, y| if x < 0.5 { [-2.0, -2.0] } else { [x, y] },
        |i| i == 7,
    );
    let identity = table(|x, y| [x, y], |_| false);
    // DVR, MIP and the label surface (stepped in a display).
    for algorithm in [0, 1, 4] {
        let mut p = params(algorithm, 1.0, 0);
        let r = renderer_n(&device, &queue, &full, N, hardware);
        r.sync_display_table(&device, &queue, Some(&heatmap_table(&identity)));
        let whole = render(&device, &queue, &r, &p);
        r.sync_display_table(&device, &queue, Some(&heatmap_table(&half)));
        let off = render(&device, &queue, &r, &p);
        p.color.use_nan_color = 1;
        p.color.nan_color = [1.0, 0.0, 0.0, 1.0];
        let off_nan = render(&device, &queue, &r, &p);
        let (a_whole, a_off) = (mean_alpha(&whole), mean_alpha(&off));
        assert!(
            a_off > 0.02 && a_off < 0.8 * a_whole,
            "mode {algorithm}: {a_off} of {a_whole}"
        );
        assert!(
            max_diff(&off, &off_nan) <= 2,
            "mode {algorithm} painted off the data"
        );
    }
}

#[test]
fn gpu_a_bricked_volume_through_an_identity_table_draws_as_its_own_box() {
    let _registry = registry::test_lock();
    let Some((device, queue, _)) = gpu() else {
        eprintln!("SKIPPED gpu_a_bricked_volume_through_an_identity_table: no GPU adapter");
        return;
    };
    let identity = table(|x, y| [x, y], |_| false);
    // DVR (the step sampler) and a classic mode (strided).
    for algorithm in [0, 3] {
        let p = params(algorithm, 1.0, 0);
        let r = bricked(&device, &queue, false);
        let own = render(&device, &queue, &r, &p);
        r.sync_display_table(&device, &queue, Some(&heatmap_table(&identity)));
        assert!(r.is_reprojected());
        let shown = render(&device, &queue, &r, &p);
        assert!(
            mean_alpha(&own) > 0.05,
            "mode {algorithm}: the box must show"
        );
        assert!(
            max_diff(&own, &shown) <= 4,
            "mode {algorithm} differs through the table"
        );
    }
}

#[test]
fn gpu_a_bricked_volume_draws_nothing_off_the_data() {
    let _registry = registry::test_lock();
    let Some((device, queue, _)) = gpu() else {
        eprintln!("SKIPPED gpu_a_bricked_volume_draws_nothing_off_the_data: no GPU adapter");
        return;
    };
    let half = table(
        |x, y| if x < 0.5 { [-2.0, -2.0] } else { [x, y] },
        |i| i == 7,
    );
    let identity = table(|x, y| [x, y], |_| false);
    // DVR, MIP and the label surface (the walk, stepped in a display).
    for algorithm in [0, 1, 4] {
        let mut p = params(algorithm, 1.0, 0);
        let r = bricked(&device, &queue, false);
        r.sync_display_table(&device, &queue, Some(&heatmap_table(&identity)));
        let whole = render(&device, &queue, &r, &p);
        r.sync_display_table(&device, &queue, Some(&heatmap_table(&half)));
        let off = render(&device, &queue, &r, &p);
        p.color.use_nan_color = 1;
        p.color.nan_color = [1.0, 0.0, 0.0, 1.0];
        let off_nan = render(&device, &queue, &r, &p);
        let (a_whole, a_off) = (mean_alpha(&whole), mean_alpha(&off));
        assert!(
            a_off > 0.02 && a_off < 0.8 * a_whole,
            "mode {algorithm}: {a_off} of {a_whole}"
        );
        assert!(
            max_diff(&off, &off_nan) <= 2,
            "mode {algorithm} painted off the data"
        );
    }
}
