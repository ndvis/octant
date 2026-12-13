use super::{
    HairlineState, Loading,
    hairline::{CHIP_DELAY, GRACE},
};
use crate::data::blocks::progress::Snapshot;
use std::time::Duration;
use web_time::Instant;

const HALF: Snapshot = Snapshot {
    bytes: 1000,
    fraction: Some(0.5),
};

/// 0.5 * (1 - e^(-8 * 0.1)): the shown fraction after one 0.1 s step to 0.5.
const FIRST_STEP: f32 = 0.275_335;

fn loading(fraction: Option<f32>) -> Option<Loading> {
    Some(Loading {
        snapshot: Snapshot { bytes: 0, fraction },
        cancellable: true,
    })
}

#[test]
fn loading_from_signals() {
    assert_eq!(Loading::from_signals(None, false, false), None);
    let blocks = Loading {
        snapshot: HALF,
        cancellable: true,
    };
    // Block progress wins over the other signals.
    assert_eq!(Loading::from_signals(Some(HALF), true, true), Some(blocks));
    // A fetch whose chunks are unplanned: no fraction, still cancellable.
    let unplanned = Loading::from_signals(Some(Snapshot::default()), false, false);
    assert_eq!(
        unplanned.map(|l| (l.fraction(), l.cancellable)),
        Some((None, true))
    );
    // Points can be stopped; metadata, coordinates and coastlines cannot.
    let points = Loading::from_signals(None, true, false);
    assert_eq!(
        points.map(|l| (l.fraction(), l.cancellable)),
        Some((None, true))
    );
    let other = Loading::from_signals(None, false, true);
    assert_eq!(
        other.map(|l| (l.fraction(), l.cancellable)),
        Some((None, false))
    );
}

fn coordinates() -> Option<Loading> {
    Some(Loading {
        snapshot: Snapshot::default(),
        cancellable: false,
    })
}

#[test]
fn hairline_follows_the_fraction_then_fills_and_fades() {
    let t0 = Instant::now();
    let mut s = HairlineState::default();
    assert!(!s.visible());
    s.step(loading(Some(0.5)), t0, 0.1);
    assert!(s.visible());
    // One step moves part of the way to 0.5, not all of it.
    assert!((s.shown - FIRST_STEP).abs() < 1e-6, "{s:?}");
    // A pause within the grace period holds the load.
    s.step(None, t0, 0.1);
    assert_eq!((s.fade, s.started), (1.0, Some(t0)));
    s.step(None, t0 + GRACE, 0.1);
    assert_eq!(
        (s.shown, s.fade, s.started, s.frozen),
        (1.0, 0.5, None, true)
    );
    assert!(s.determinate(t0 + GRACE));
    s.step(None, t0 + GRACE, 0.1);
    assert!(!s.visible());
}

#[test]
fn aborted_hairline_fades_where_it_stood() {
    let t0 = Instant::now();
    let mut s = HairlineState::default();
    s.step(loading(Some(0.5)), t0, 0.1);
    s.abort();
    // No grace after an abort.
    s.step(None, t0, 0.1);
    assert!((s.shown - FIRST_STEP).abs() < 1e-6, "{s:?}");
    assert_eq!((s.fade, s.started, s.frozen), (0.5, None, true));
    // The next load starts over, not aborted.
    s.step(loading(None), t0, 0.1);
    assert_eq!((s.shown, s.aborted, s.determinate(t0)), (0.0, false, false));
}

#[test]
fn a_stop_ends_the_load_while_others_still_run() {
    let t0 = Instant::now();
    let mut s = HairlineState::default();
    s.step(loading(Some(0.5)), t0, 0.1);
    s.abort();
    // Coordinates still load: a new load starts, not stopped, not slow.
    let t1 = t0 + CHIP_DELAY;
    s.step(coordinates(), t1, 0.1);
    assert_eq!((s.started, s.aborted, s.shown), (Some(t1), false, 0.0));
    assert!(!s.slow(t1));
    // A fetch after it shows its own figure and fills when done.
    s.step(loading(Some(0.9)), t1, 0.1);
    s.step(None, t1, 0.1);
    s.step(None, t1 + GRACE, 0.1);
    assert_eq!(s.shown, 1.0);
}

#[test]
fn chip_waits_for_slow_loads() {
    let t0 = Instant::now();
    let mut s = HairlineState::default();
    s.step(loading(None), t0, 0.0);
    assert!(!s.slow(t0 + CHIP_DELAY - Duration::from_millis(1)));
    assert!(s.slow(t0 + CHIP_DELAY));
    // A new load after the grace period restarts the delay.
    let t1 = t0 + CHIP_DELAY;
    s.step(None, t1, 0.0);
    s.step(None, t1 + GRACE, 0.0);
    s.step(loading(None), t1 + GRACE, 0.0);
    assert!(!s.slow(t1 + GRACE));
}

#[test]
fn a_short_gap_keeps_the_figure_and_the_stop_button() {
    let t0 = Instant::now();
    let mut s = HairlineState::default();
    s.step(loading(Some(0.5)), t0, 0.1);
    // Between batches only coordinates load, reporting no figure.
    let t1 = t0 + GRACE / 2;
    s.step(coordinates(), t1, 0.1);
    let running = s.running(t1).map(|l| (l.fraction(), l.cancellable));
    assert_eq!(running, Some((Some(0.5), true)));
    assert!(s.determinate(t1));
}

#[test]
fn a_long_gap_drops_the_figure_and_the_stop_button() {
    let t0 = Instant::now();
    let mut s = HairlineState::default();
    s.step(loading(Some(0.98)), t0, 0.1);
    // Blocks are done; coordinates keep loading past the grace period.
    let t1 = t0 + GRACE;
    s.step(coordinates(), t1, 0.1);
    let running = s.running(t1).map(|l| (l.fraction(), l.cancellable));
    assert_eq!(running, Some((None, false)));
    assert!(!s.determinate(t1));
}

#[test]
fn the_chip_keeps_left_of_a_compass_it_would_overlap() {
    use super::chip::right_edge;
    use egui::{Rect, pos2, vec2};
    let canvas = Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 600.0));
    let size = Some(vec2(300.0, 30.0));
    // The dial in its corner: the chip ends 16 px left of it.
    let corner_dial = Rect::from_min_max(pos2(936.0, 18.0), pos2(984.0, 66.0));
    assert_eq!(right_edge(canvas, 2.0, size, Some(corner_dial)), 920.0);
    // Dragged near the corner, under the chip: left of it again.
    let near = corner_dial.translate(vec2(-60.0, 0.0));
    assert_eq!(right_edge(canvas, 2.0, size, Some(near)), 860.0);
    // Dragged to the bottom, hidden, or the chip not sized yet: the corner.
    let low = corner_dial.translate(vec2(0.0, 400.0));
    assert_eq!(right_edge(canvas, 2.0, size, Some(low)), 992.0);
    assert_eq!(right_edge(canvas, 2.0, size, None), 992.0);
    assert_eq!(right_edge(canvas, 2.0, None, Some(corner_dial)), 992.0);
}
