//! Atlas slot clamping and root-level selection (`setup.rs`).

use super::{Off, cached_slots, choose_roots};
use crate::data::multiscale::bricks::Bricks;
use crate::data::multiscale::{Multiscale, ScaleLevel};

const XYZ: [usize; 3] = [2, 1, 0];

/// A Beechnut-shaped 5-level (z, y, x) pyramid: level 2 has 7x4x4 = 112
/// bricks, level 3 has 4x2x2 = 16 bricks, level 4 has 2x1x1 = 2 bricks.
fn beechnut_pyramid() -> Multiscale {
    let shapes = [
        [1546, 1024, 1024],
        [773, 512, 512],
        [387, 256, 256],
        [194, 128, 128],
        [97, 64, 64],
    ];
    Multiscale {
        name: "beechnut".into(),
        dims: vec!["z".into(), "y".into(), "x".into()],
        levels: shapes
            .into_iter()
            .enumerate()
            .map(|(l, shape)| ScaleLevel {
                path: format!("{l}"),
                shape: shape.to_vec(),
                factor: vec![(1u64 << l) as f64; 3],
                offset: vec![0.0; 3],
            })
            .collect(),
    }
}

#[test]
fn the_atlas_never_outgrows_the_block_cache() {
    let gib = 1 << 30;
    // 64 slots a layer of 1 MiB bricks: 8 layers fit in half a GiB.
    assert_eq!(cached_slots([8, 8, 24], gib, 1), [8, 8, 8]);
    assert_eq!(cached_slots([8, 8, 6], gib, 1), [8, 8, 6]);
    assert_eq!(cached_slots([8, 8, 6], gib, 4), [8, 8, 2]);
    assert_eq!(cached_slots([8, 8, 6], 0, 1), [8, 8, 1]);
    assert_eq!(cached_slots([8, 8, 6], gib, usize::MAX), [8, 8, 1]);
}

#[test]
fn choose_roots_keeps_plotted_level_when_it_fits() {
    let set = beechnut_pyramid();
    let bricks = Bricks {
        set: &set,
        dims: XYZ,
    };
    let window = bricks.grid().map(|g| 0..g);
    let (level, roots) = choose_roots(&bricks, 2, &window, 384).expect("fits desktop atlas");
    assert_eq!((level, roots.len()), (2, 112));
}

#[test]
fn choose_roots_steps_coarser_when_plotted_level_exceeds_half_atlas() {
    let set = beechnut_pyramid();
    let bricks = Bricks {
        set: &set,
        dims: XYZ,
    };
    let window = bricks.grid().map(|g| 0..g);
    // Web atlas: 192 slots (half = 96 < 112 at level 2); steps to level 3 (16).
    let (level, roots) = choose_roots(&bricks, 2, &window, 192).expect("steps to level 3");
    assert_eq!((level, roots.len()), (3, 16));
    assert!(roots.iter().all(|k| k.level == 3));
}

#[test]
fn choose_roots_reports_roots_when_even_coarsest_exceeds_half_atlas() {
    let set = beechnut_pyramid();
    let bricks = Bricks {
        set: &set,
        dims: XYZ,
    };
    let window = bricks.grid().map(|g| 0..g);
    // Coarsest level 4 has 2 bricks (> half of 2 slots); reports plotted level 2's 112.
    assert_eq!(
        choose_roots(&bricks, 2, &window, 2),
        Err(Off::Roots(112, 2))
    );
}

#[test]
fn choose_roots_respects_alignment() {
    let mut set = beechnut_pyramid();
    // Level 3 unaligned: cannot step to it from level 2.
    set.levels[3].factor = vec![7.5; 3];
    let bricks = Bricks {
        set: &set,
        dims: XYZ,
    };
    let window = bricks.grid().map(|g| 0..g);
    assert_eq!(
        choose_roots(&bricks, 2, &window, 192),
        Err(Off::Roots(112, 192))
    );

    // Plotted level itself unaligned: reports Uneven.
    set.levels[2].factor = vec![3.5; 3];
    let bricks = Bricks {
        set: &set,
        dims: XYZ,
    };
    assert_eq!(choose_roots(&bricks, 2, &window, 384), Err(Off::Uneven));
    // Start past MAX_LEVELS or set.len(): reports Uneven, never Roots(0, _).
    assert_eq!(
        choose_roots(&bricks, set.len(), &window, 384),
        Err(Off::Uneven)
    );
}
