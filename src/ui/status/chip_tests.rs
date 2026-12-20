//! The chip over a real, slow fetch: its Stop button is the top bar's last
//! stop, and pressing it gives focus back to the bar once the chip goes.

use crate::app::OctantApp;
use crate::app::slow_store::slow_app;
use crate::ui::keyboard::{self, focus};
use crate::ui::test_input::Harness;
use egui::{Id, Key, Modifiers, Rect, Ui, pos2};
use std::time::Duration;
use web_time::Instant;

const SCREEN: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1400.0, 300.0));

fn run(app: &mut OctantApp) -> impl FnMut(&mut Ui) + '_ {
    |ui| {
        keyboard::dispatch(app, ui.ctx(), false);
        crate::ui::top_bar::show_top_bar(app, ui);
        let canvas = ui.available_rect_before_wrap();
        super::show_loading_hairline(app, ui.ctx(), canvas);
        focus::end_frame(ui.ctx());
    }
}

/// The slow store's app with lookahead fetches pending (nothing here
/// polls their results) and its coordinates already arrived, so Stop
/// leaves nothing loading: the chip goes with the load.
fn fetching_app() -> OctantApp {
    let mut app = slow_app(Duration::from_millis(10));
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.data.coordinate_loader.pending_count() > 0 {
        assert!(Instant::now() < deadline, "coordinates never arrived");
        app.poll_coordinate_results();
        std::thread::sleep(Duration::from_millis(1));
    }
    app.prefetch_animated_ranges();
    assert!(app.data.block_prefetcher.pending_count() > 0);
    app
}

/// Focus entered into the bar with F10, which shows the chip at once; the
/// bar's entry and the chip's Stop button.
fn entered(app: &mut OctantApp, h: &mut Harness) -> (Option<Id>, Option<Id>) {
    h.settle(2, &mut run(app));
    h.press(Key::F10, Modifiers::NONE, &mut run(app));
    let entry = focus::last(&h.ctx).map(|f| f.id);
    h.settle(2, &mut run(app));
    let stop = super::chip_stop(&h.ctx).map(|r| r.id);
    assert!(stop.is_some(), "the chip shows with focus in the bar");
    (entry, stop)
}

#[test]
fn stop_aborts_and_gives_focus_back_to_the_bar() {
    let mut app = fetching_app();
    let mut h = Harness::new(SCREEN);
    let (entry, stop) = entered(&mut app, &mut h);
    // End reaches the Stop button, the bar's last stop.
    h.press(Key::End, Modifiers::NONE, &mut run(&mut app));
    assert_eq!(focus::last(&h.ctx).map(|f| f.id), stop);
    h.press(Key::Enter, Modifiers::NONE, &mut run(&mut app));
    assert_eq!(super::Loading::from_app(&app), None);
    h.settle(3, &mut run(&mut app));
    assert_eq!(super::chip_stop(&h.ctx).map(|r| r.id), None);
    assert_eq!(focus::last(&h.ctx).map(|f| f.id), entry);
}

#[test]
fn the_chip_never_takes_focus_while_the_bar_slides_away() {
    let mut app = fetching_app();
    let mut h = Harness::new(SCREEN);
    let (_, stop) = entered(&mut app, &mut h);
    // A slow load: the chip shows whatever holds focus.
    let started = Instant::now().checked_sub(super::hairline::CHIP_DELAY);
    app.ui.layout.loading_hairline.started = started;
    // While the bar slides away it registers nothing: the chip drawn then
    // must not become where focus enters the bar.
    h.press(Key::T, Modifiers::NONE, &mut run(&mut app));
    assert!(!app.ui.layout.show_top_bar);
    for _ in 0..20 {
        h.settle(1, &mut run(&mut app));
        assert_ne!(focus::last(&h.ctx).map(|f| f.id), stop);
    }
    assert_eq!(
        super::chip_stop(&h.ctx).map(|r| r.id),
        stop,
        "the chip shows"
    );
}
