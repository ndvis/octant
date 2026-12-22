//! Smooth camera motion: release inertia (flick-to-spin / glide-to-stop) and
//! damped scroll zoom, with tunable physics parameters.
//!
//! All types are zero-allocation `Copy` values stored inside `NavigationState`.

pub use super::camera_tween::CameraPreset;
use super::camera_tween::CameraTween;
use crate::app::controllers::controller_for;
use crate::app::state::NavigationState;
use crate::plots::PlotType;
use egui::{Pos2, Rect, Vec2};

const MIN_ZOOM_LOG: f32 = 1e-4;

/// Tunable parameters for smooth camera inertia, zoom damping, and transitions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraMotionParams {
    /// Master switch for smooth inertia, damped wheel zoom, and reset/compass tweens.
    pub enabled: bool,
    /// Exponential coast-to-stop time constant (seconds).
    pub coast_tau: f32,
    /// Exponential wheel-zoom damping time constant (seconds).
    pub zoom_tau: f32,
    /// EMA smoothing weight for drag release velocity (`0..=1`).
    pub velocity_ema: f32,
    /// Minimum speed (pt/s) below which coasting snaps to rest.
    pub min_coast_speed: f32,
    /// Maximum capped release speed (pt/s).
    pub max_coast_speed: f32,
    /// Maximum pause before release (ms) that still launches inertia.
    pub release_pause_ms: f32,
    /// Duration (seconds) of cubic-eased reset and compass transitions.
    pub tween_duration: f32,
}

impl Default for CameraMotionParams {
    fn default() -> Self {
        Self {
            enabled: true,
            coast_tau: 0.16,
            zoom_tau: 0.0,
            velocity_ema: 0.45,
            min_coast_speed: 12.0,
            max_coast_speed: 4000.0,
            release_pause_ms: 50.0,
            tween_duration: 0.28,
        }
    }
}

/// Whether a coasting velocity drives orbit/drag or pan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DragKind {
    #[default]
    Orbit,
    Pan,
}

/// Per-viewport smooth motion state (inertia, damped zoom, and transitions).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraMotion {
    pub params: CameraMotionParams,
    velocity: Vec2,
    drag_kind: DragKind,
    dragging: bool,
    last_move_time: f64,
    pending_zoom_log: f32,
    zoom_anchor: Pos2,
    pub(super) tween: Option<CameraTween>,
}

impl CameraMotion {
    /// Immediately stops inertia, pending zoom, and any active transition.
    pub fn cancel(&mut self) {
        self.velocity = Vec2::ZERO;
        self.dragging = false;
        self.pending_zoom_log = 0.0;
        self.tween = None;
    }

    #[cfg(test)]
    pub(crate) fn is_active(&self) -> bool {
        self.tween.is_some()
            || self.velocity.length() >= self.params.min_coast_speed
            || self.pending_zoom_log.abs() >= MIN_ZOOM_LOG
    }

    /// Marks the start of a frame's drag input and updates tracked release velocity.
    pub fn record_drag(&mut self, delta: Vec2, dt: f32, now: f64, kind: DragKind) {
        if !self.params.enabled {
            self.cancel();
            return;
        }
        self.tween = None;
        self.dragging = true;
        if self.drag_kind != kind {
            self.velocity = Vec2::ZERO;
            self.drag_kind = kind;
        }
        let pause = f64::from(self.params.release_pause_ms) * 1e-3;
        if delta.length_sq() < 1e-4 {
            if now - self.last_move_time > pause {
                self.velocity = Vec2::ZERO;
            }
            return;
        }
        self.last_move_time = now;
        let dt = dt.clamp(1.0 / 240.0, 0.1);
        let raw = delta / dt;
        let len = raw.length();
        let max_speed = self.params.max_coast_speed.max(1.0);
        let sample = if len > max_speed {
            raw * (max_speed / len)
        } else {
            raw
        };
        let ema = self.params.velocity_ema.clamp(0.05, 1.0);
        self.velocity += (sample - self.velocity) * ema;
    }

    /// Marks that no drag occurred this frame (allowing recorded velocity to coast
    /// unless the pointer paused before release). The pause allows one frame of
    /// `dt`, so slow frames still coast.
    pub fn end_drag(&mut self, now: f64, dt: f32) {
        let pause = f64::from(self.params.release_pause_ms) * 1e-3;
        let allowed = pause + f64::from(dt.clamp(0.0, 0.1));
        if self.dragging && now - self.last_move_time > allowed {
            self.velocity = Vec2::ZERO;
        }
        self.dragging = false;
    }

    /// Queues multiplicative zoom (`factor`) about `anchor` for smooth damping.
    pub fn queue_zoom(&mut self, factor: f32, anchor: Pos2) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        self.tween = None;
        self.pending_zoom_log = (self.pending_zoom_log + factor.ln()).clamp(-4.0, 4.0);
        self.zoom_anchor = anchor;
    }
}

impl NavigationState {
    /// Advances smooth camera motion (transitions, damped zoom, and release inertia)
    /// by `dt` seconds. Returns `true` if the camera moved this frame.
    pub fn step_motion(&mut self, dt: f32, canvas_rect: Rect, plot_type: PlotType) -> bool {
        if !self.motion.params.enabled {
            self.motion.cancel();
            return false;
        }
        let dt = dt.clamp(1.0 / 240.0, 0.05);
        if let Some(tween) = self.motion.tween {
            self.motion.tween = tween.advance(self, dt);
            return true;
        }
        let zoomed = self.step_zoom(dt, canvas_rect, plot_type);
        let coasted = self.step_inertia(dt, canvas_rect, plot_type);
        zoomed || coasted
    }

    fn step_zoom(&mut self, dt: f32, canvas_rect: Rect, plot_type: PlotType) -> bool {
        if self.motion.pending_zoom_log.abs() < MIN_ZOOM_LOG {
            self.motion.pending_zoom_log = 0.0;
            return false;
        }
        let tau = self.motion.params.zoom_tau.max(1e-3);
        let alpha = 1.0 - (-dt / tau).exp();
        let step_log = if self.motion.pending_zoom_log.abs() < MIN_ZOOM_LOG * 4.0 {
            std::mem::take(&mut self.motion.pending_zoom_log)
        } else {
            let s = self.motion.pending_zoom_log * alpha;
            self.motion.pending_zoom_log -= s;
            s
        };
        controller_for(plot_type).handle_zoom(
            self,
            step_log.exp(),
            self.motion.zoom_anchor,
            canvas_rect,
        );
        true
    }

    fn step_inertia(&mut self, dt: f32, canvas_rect: Rect, plot_type: PlotType) -> bool {
        let min_speed = self.motion.params.min_coast_speed.max(0.5);
        if self.motion.dragging || self.motion.velocity.length() < min_speed {
            if !self.motion.dragging {
                self.motion.velocity = Vec2::ZERO;
            }
            return false;
        }
        let delta = self.motion.velocity * dt;
        let controller = controller_for(plot_type);
        match self.motion.drag_kind {
            // The globe coasts as its grab turned it, so releasing keeps the speed.
            DragKind::Orbit => {
                let c = canvas_rect.center();
                if !controller.handle_sphere_grab(self, c, c + delta, canvas_rect) {
                    controller.handle_drag(self, delta);
                }
            }
            DragKind::Pan => controller.handle_pan(self, delta, canvas_rect),
        }
        let tau = self.motion.params.coast_tau.max(1e-3);
        self.motion.velocity *= (-dt / tau).exp();
        if self.motion.velocity.length() < min_speed {
            self.motion.velocity = Vec2::ZERO;
        }
        true
    }
}
