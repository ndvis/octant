use super::view::{ViewTable, decide};
use crate::app::detail::{SETTLE, settled};

const FULL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const VIEW: [f32; 4] = [0.4, 0.4, 0.5, 0.5];

#[test]
fn zoomed_out_keeps_or_restores_the_global_table() {
    assert_eq!(decide(FULL, FULL, 1.0, true), ViewTable::Keep);
    assert_eq!(
        decide([0.3, 0.3, 0.6, 0.6], VIEW, 1.5, true),
        ViewTable::Global
    );
}

#[test]
fn a_resting_zoomed_view_gets_a_table_with_a_margin() {
    let ViewTable::Over(quad) = decide(FULL, VIEW, 10.0, true) else {
        panic!("no view table");
    };
    let want = [0.35, 0.35, 0.55, 0.55];
    let near = quad.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6);
    assert!(near, "{quad:?}");
    // Moving: nothing new is built.
    assert_eq!(decide(FULL, VIEW, 10.0, false), ViewTable::Keep);
}

#[test]
fn a_view_table_holds_until_the_view_leaves_or_zooms_well_past_it() {
    let placed = [0.35, 0.35, 0.55, 0.55];
    assert_eq!(decide(placed, VIEW, 10.0, true), ViewTable::Keep);
    assert_eq!(decide(placed, VIEW, 10.0, false), ViewTable::Keep);
    // Panned out of it: the global table while moving, a new one at rest.
    let away = [0.6, 0.6, 0.7, 0.7];
    assert_eq!(decide(placed, away, 10.0, false), ViewTable::Global);
    assert!(matches!(
        decide(placed, away, 10.0, true),
        ViewTable::Over(_)
    ));
    // Zoomed far into it: a finer one.
    let deep = [0.44, 0.44, 0.45, 0.45];
    assert!(matches!(
        decide(placed, deep, 100.0, true),
        ViewTable::Over(_)
    ));
}

#[test]
fn a_view_over_most_of_the_quad_stays_global() {
    let wide = [0.1, 0.2, 0.9, 0.8];
    assert_eq!(decide(FULL, wide, 3.0, true), ViewTable::Keep);
}

#[test]
fn a_view_off_the_quad_does_not_build_a_degenerate_table() {
    let off = [1.0, 0.2, 1.0, 0.5];
    assert_eq!(decide(FULL, off, 10.0, true), ViewTable::Keep);
    assert_eq!(
        decide([0.3, 0.3, 0.6, 0.6], off, 10.0, true),
        ViewTable::Global
    );
}

#[test]
fn settled_waits_for_gestures_to_stop() {
    let mut seen = None;
    // First frame with a new value starts the SETTLE timer.
    assert_eq!(settled(&mut seen, VIEW, 1.0), Some(SETTLE));
    let wait = settled(&mut seen, VIEW, 1.0 + SETTLE * 0.5);
    assert!(wait.is_some_and(|w| (w - SETTLE * 0.5).abs() < 1e-6));
    // Once SETTLE has elapsed with no change, the value is settled.
    assert_eq!(settled(&mut seen, VIEW, 1.0 + SETTLE + 1e-6), None);
}
