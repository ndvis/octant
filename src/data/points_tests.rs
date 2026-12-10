//! Tests for the loaded-points density grid and the colour range.

use std::sync::Arc;

use super::points::{DENSITY_GRID_RES, PointBatch, compute_percentile_range, count_density};

fn batch(origin: [f64; 3], positions: &[f32]) -> PointBatch {
    PointBatch {
        id: 0,
        origin,
        positions: Arc::from(positions),
        color: Arc::from(vec![0.0; positions.len() / 3]),
        size: None,
        bounds: (origin, origin),
        value_origin: None,
        locator: None,
    }
}

#[test]
fn density_counts_points_per_cell_and_removes_them() {
    let bbox = ([100.0, 200.0, 0.0], [356.0, 456.0, 10.0]);
    // 256 m over 256 cells: 1 m cells. Points at (0.5, 0.5), (0.7, 0.2), (255.5, 3.5) and one
    // past the box (clamped into the last cell).
    let b = batch(
        [100.0, 200.0, 0.0],
        &[
            0.5, 0.5, 1.0, 0.7, 0.2, 1.0, 255.5, 3.5, 1.0, 300.0, 300.0, 1.0,
        ],
    );
    let mut grid = vec![0u32; DENSITY_GRID_RES * DENSITY_GRID_RES];
    count_density(&mut grid, &b, bbox, false);
    assert_eq!(grid[0], 2);
    assert_eq!(grid[3 * DENSITY_GRID_RES + 255], 1);
    assert_eq!(grid[DENSITY_GRID_RES * DENSITY_GRID_RES - 1], 1);
    assert_eq!(grid.iter().sum::<u32>(), 4);

    count_density(&mut grid, &b, bbox, true);
    assert_eq!(grid.iter().sum::<u32>(), 0);
}

#[test]
fn a_range_of_one_value_still_has_width() {
    // 12345 + 1e-6 rounds back to 12345 in f32: the range must still be wider than zero.
    let one: [f32; 3] = [12345.0; 3];
    let (lo, hi) =
        compute_percentile_range([one.as_slice()].into_iter(), 3, 0.0, 1.0).unwrap_or_default();
    assert_eq!(lo, 12345.0);
    assert_eq!(hi, 12345.0f32.next_up());
}

#[test]
fn the_range_samples_every_column_and_skips_non_finite_values() {
    let a: [f32; 3] = [1.0, f32::NAN, 3.0];
    let b: [f32; 2] = [f32::INFINITY, 2.0];
    let range = compute_percentile_range([a.as_slice(), b.as_slice()].into_iter(), 5, 0.0, 1.0);
    assert_eq!(range, Some((1.0, 3.0)));
}
