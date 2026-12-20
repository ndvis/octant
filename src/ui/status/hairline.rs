//! A 2 px line flush under the top bar while anything loads: filled to the
//! fraction downloaded, else a segment sweeping across. It takes no layout
//! space, so a fetch starting never moves the toolbar.

use super::Loading;
use crate::app::OctantApp;
use crate::data::blocks::progress::Snapshot;
use egui::{Context, Id, LayerId, Order, Rect, vec2};
use std::time::Duration;
use web_time::Instant;

pub(super) const HEIGHT: f32 = 2.0;
/// Seconds the line takes to fade out once loading ends.
const FADE_SECS: f32 = 0.2;
/// How fast the shown fraction follows the downloaded one (per second).
const FOLLOW_RATE: f32 = 8.0;
/// One sweep across: slower than a 60 FPS sweep would be, as the line
/// redraws at the 50 ms loading cadence (`app/ui.rs`).
const SWEEP_SECS: f64 = 1.2;
/// The sweeping segment's share of the width.
const SWEEP_SHARE: f32 = 0.3;
/// Loads shorter than this show the line only; longer ones the chip too.
pub(super) const CHIP_DELAY: Duration = Duration::from_millis(1500);

/// A pause in loading shorter than this (a frame between block batches)
/// continues the same load, so the line and chip do not restart.
pub(super) const GRACE: Duration = Duration::from_millis(300);

/// The line's motion across frames (`app.ui.layout.loading_hairline`).
#[derive(Clone, Copy, Debug, Default)]
pub struct HairlineState {
    /// When the running load began; `None` when idle.
    pub(super) started: Option<Instant>,
    /// When loading paused, while within [`GRACE`].
    pub(super) idle_since: Option<Instant>,
    /// The last downloaded figure and when it was seen: kept through gaps
    /// under [`GRACE`] (frames between batches report none), then dropped
    /// for the sweep, so a load that moves on to coordinates never looks stuck.
    pub(super) figure: Option<(Snapshot, Instant)>,
    /// When Stop last could cancel part of the load: the button stays
    /// through gaps under [`GRACE`], so it does not flicker.
    pub(super) cancellable_at: Option<Instant>,
    /// The fraction drawn, following the downloaded one.
    pub(super) shown: f32,
    /// 1 while loading, down to 0 as the line fades out.
    pub(super) fade: f32,
    /// Stopped by the user: fades out where it stood, never filling up.
    pub(super) aborted: bool,
    /// Fading out at `shown` (finished with a figure, or stopped), not sweeping.
    pub(super) frozen: bool,
}

/// Whether `then` lies within [`GRACE`] before `now`.
fn recent(then: Instant, now: Instant) -> bool {
    now.duration_since(then) < GRACE
}

impl HairlineState {
    /// Advances by `dt` seconds to `loading`, this frame's state.
    pub(super) fn step(&mut self, loading: Option<Loading>, now: Instant, dt: f32) {
        let Some(loading) = loading else {
            return self.pause(now, dt);
        };
        // A stopped load is over even while something else still loads.
        if self.started.is_none() || self.aborted {
            *self = Self {
                started: Some(now),
                ..Self::default()
            };
        }
        self.idle_since = None;
        self.fade = 1.0;
        if loading.fraction().is_some() {
            self.figure = Some((loading.snapshot, now));
        }
        if loading.cancellable {
            self.cancellable_at = Some(now);
        }
        if let Some(target) = self.figure_at(now).and_then(|s| s.fraction) {
            self.shown += (target - self.shown) * (1.0 - (-FOLLOW_RATE * dt).exp());
        }
    }

    /// Nothing loads this frame: holds through a short pause, then fills
    /// (a finished load with a figure) and fades out.
    fn pause(&mut self, now: Instant, dt: f32) {
        if self.started.is_some() {
            let idle = *self.idle_since.get_or_insert(now);
            if !self.aborted && recent(idle, now) {
                return;
            }
            let finished = !self.aborted && self.figure_at(idle).is_some();
            if finished {
                self.shown = 1.0;
            }
            self.frozen = finished || self.aborted;
            self.started = None;
            self.idle_since = None;
        }
        self.fade = (self.fade - dt / FADE_SECS).max(0.0);
    }

    /// The figure seen within [`GRACE`] before `now`.
    fn figure_at(&self, now: Instant) -> Option<Snapshot> {
        self.figure
            .filter(|&(_, seen)| recent(seen, now))
            .map(|(snapshot, _)| snapshot)
    }

    /// Whether the line shows a fraction at `now` (else it sweeps).
    pub(super) fn determinate(&self, now: Instant) -> bool {
        match self.started {
            Some(_) => self.figure_at(now).is_some(),
            None => self.frozen,
        }
    }

    /// What the chip shows while a load runs (or pauses within [`GRACE`]).
    pub(super) fn running(&self, now: Instant) -> Option<Loading> {
        self.started?;
        Some(Loading {
            snapshot: self.figure_at(now).unwrap_or_default(),
            cancellable: self.cancellable_at.is_some_and(|t| recent(t, now)),
        })
    }

    /// The user stopped the running fetches.
    pub fn abort(&mut self) {
        self.aborted = true;
    }

    /// Whether the line is drawn (loading or fading out).
    pub fn visible(&self) -> bool {
        self.fade > 0.0
    }

    /// Whether the running load is old enough for the chip.
    pub(super) fn slow(&self, now: Instant) -> bool {
        self.started
            .is_some_and(|s| now.duration_since(s) >= CHIP_DELAY)
    }
}

/// Steps the line to this frame's loading and draws it along the top of
/// `canvas` (flush under the top bar or its hidden strip), with the chip.
pub fn show_loading_hairline(app: &mut OctantApp, ctx: &Context, canvas: Rect) {
    let loading = Loading::from_app(app);
    let now = Instant::now();
    let dt = ctx.input(|i| i.stable_dt).min(0.1);
    let state = &mut app.ui.layout.loading_hairline;
    state.step(loading, now, dt);
    let state = *state;
    let shown = state.visible() && app.export.pending_export.is_none();
    if shown {
        let line = Rect::from_min_size(canvas.left_top(), vec2(canvas.width(), HEIGHT));
        paint(ctx, line, &state, now);
    }
    // The chip also hides through here, so it forgets its rect and Stop's
    // focus once the load ends.
    match state.running(now).filter(|_| shown) {
        Some(loading) => super::chip::show_chip(app, ctx, canvas, loading, state.slow(now)),
        None => super::chip::hide(ctx),
    }
}

/// The track and the bar: the shown fraction, or the sweeping segment.
fn paint(ctx: &Context, line: Rect, state: &HairlineState, now: Instant) {
    let visuals = &ctx.global_style().visuals;
    let track = visuals.widgets.noninteractive.bg_stroke.color;
    // Monochrome: the strong text color reads on dark and light themes.
    let bar = visuals.strong_text_color();
    // A painter-only layer draws after its order's areas: in Background,
    // over the canvas and under every floating panel.
    let id = Id::unique("loading_hairline");
    let painter = ctx.layer_painter(LayerId::new(Order::Background, id));
    painter.rect_filled(line, 0.0, track.gamma_multiply(0.5 * state.fade));
    let (from, to) = if state.determinate(now) {
        (0.0, state.shown)
    } else {
        // The segment enters from the left edge and leaves past the right.
        let time = ctx.input(|i| i.time);
        let t = (time % SWEEP_SECS / SWEEP_SECS) as f32;
        let start = t * (1.0 + SWEEP_SHARE) - SWEEP_SHARE;
        (start.max(0.0), (start + SWEEP_SHARE).min(1.0))
    };
    let x = |f: f32| line.left() + f * line.width();
    let rect = Rect::from_x_y_ranges(x(from)..=x(to), line.y_range());
    painter.rect_filled(rect, 0.0, bar.gamma_multiply(state.fade));
}
