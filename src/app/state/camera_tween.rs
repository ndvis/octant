//! Cubic-eased camera transitions (`CameraTween`).

use crate::app::controllers::{PlotController, controller_for};
use crate::app::state::NavigationState;
use crate::plots::PlotType;
use crate::plots::camera::PITCH_LIMIT;
use crate::utils::ease_in_out_cubic;
use egui::Vec2;
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, FRAC_PI_4, PI, TAU};

/// Standard 3D camera viewpoint presets triggered by smooth `CameraTween`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraPreset {
    Front,
    Side,
    Top,
    Isometric,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PlanarPose {
    zoom: f32,
    pan: Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose3D {
    rx: f32,
    ry: f32,
    tilt: f32,
    heading: f32,
    zoom: f32,
    target: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TweenKind {
    Planar {
        is_line: bool,
        from: PlanarPose,
        to: PlanarPose,
    },
    Camera3D {
        from: Pose3D,
        to: Pose3D,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CameraTween {
    kind: TweenKind,
    elapsed: f32,
    duration: f32,
}

impl CameraTween {
    pub(super) fn advance(mut self, nav: &mut NavigationState, dt: f32) -> Option<Self> {
        self.elapsed += dt;
        let raw_t = (self.elapsed / self.duration.max(1e-3)).clamp(0.0, 1.0);
        apply_tween(nav, self.kind, ease_in_out_cubic(raw_t));
        (raw_t < 1.0).then_some(self)
    }
}

impl NavigationState {
    fn pose_3d(&self) -> Pose3D {
        Pose3D {
            rx: self.sphere_rotation_x,
            // Wrapped: a reset leaves yaw near 0, keeping f32 steps for dragging.
            ry: self.sphere_rotation_y.rem_euclid(TAU),
            tilt: self.sphere_tilt,
            heading: self.sphere_heading,
            zoom: self.sphere_zoom,
            target: self.orbit_target,
        }
    }

    fn set_tween(&mut self, kind: TweenKind) {
        self.motion.cancel();
        let duration = self.motion.params.tween_duration.max(0.01);
        self.motion.tween = Some(CameraTween {
            kind,
            elapsed: 0.0,
            duration,
        });
    }

    fn planar_pose(&self, is_line: bool) -> PlanarPose {
        if is_line {
            PlanarPose {
                zoom: self.line_zoom,
                pan: self.line_pan,
            }
        } else {
            PlanarPose {
                zoom: self.heatmap_zoom,
                pan: self.heatmap_pan,
            }
        }
    }

    /// Smoothly eases the active plot back to its default view, the one
    /// `PlotController::reset_view` sets.
    pub fn start_reset_tween(&mut self, plot_type: PlotType) {
        let controller = controller_for(plot_type);
        let mut home = self.clone();
        controller.reset_view(&mut home);
        let kind = match controller {
            PlotController::Orbit(_) => {
                let from = self.pose_3d();
                let to = home.pose_3d();
                let ry = shortest_angle_target(from.ry, to.ry);
                let heading = shortest_angle_target(from.heading, to.heading);
                TweenKind::Camera3D {
                    from,
                    to: Pose3D { ry, heading, ..to },
                }
            }
            PlotController::Heatmap | PlotController::Line => {
                let is_line = controller == PlotController::Line;
                TweenKind::Planar {
                    is_line,
                    from: self.planar_pose(is_line),
                    to: home.planar_pose(is_line),
                }
            }
        };
        self.set_tween(kind);
    }

    /// Smoothly eases 3D camera yaw to `target_yaw` along the shortest angular arc.
    pub fn start_yaw_tween(&mut self, target_yaw: f32) {
        let from = self.pose_3d();
        let to = Pose3D {
            ry: shortest_angle_target(from.ry, target_yaw),
            ..from
        };
        self.set_tween(TweenKind::Camera3D { from, to });
    }

    /// Smoothly aligns (or snaps, when smooth motion is off) a rotated 3D globe's
    /// heading back to North-up without changing its horizon tilt or viewed lon/lat.
    pub fn start_sphere_north_tween(&mut self) {
        if !self.motion.params.enabled {
            self.motion.cancel();
            self.sphere_heading = 0.0;
            return;
        }
        let from = self.pose_3d();
        let to = Pose3D {
            heading: shortest_angle_target(from.heading, 0.0),
            ..from
        };
        self.set_tween(TweenKind::Camera3D { from, to });
    }

    /// Smoothly eases (or snaps, when smooth motion is off) a 3D camera to a
    /// standard viewpoint preset.
    pub fn start_preset_tween(&mut self, preset: CameraPreset) {
        let (rx, ry) = match preset {
            CameraPreset::Front => (0.0, 0.0),
            CameraPreset::Side => (0.0, FRAC_PI_2),
            CameraPreset::Top => (PITCH_LIMIT, 0.0),
            // True isometric: looking down atan(1/sqrt 2), about 35.26 degrees.
            CameraPreset::Isometric => (FRAC_1_SQRT_2.atan(), -FRAC_PI_4),
        };
        if !self.motion.params.enabled {
            self.motion.cancel();
            self.sphere_rotation_x = rx;
            self.sphere_rotation_y = ry;
            self.sphere_tilt = 0.0;
            self.sphere_heading = 0.0;
            return;
        }
        let from = self.pose_3d();
        let to = Pose3D {
            rx,
            ry: shortest_angle_target(from.ry, ry),
            tilt: 0.0,
            heading: shortest_angle_target(from.heading, 0.0),
            ..from
        };
        self.set_tween(TweenKind::Camera3D { from, to });
    }
}

fn apply_tween(nav: &mut NavigationState, kind: TweenKind, t: f32) {
    match kind {
        TweenKind::Planar { is_line, from, to } => {
            let (zoom, pan) = if is_line {
                (&mut nav.line_zoom, &mut nav.line_pan)
            } else {
                (&mut nav.heatmap_zoom, &mut nav.heatmap_pan)
            };
            *zoom = from.zoom + (to.zoom - from.zoom) * t;
            *pan = from.pan + (to.pan - from.pan) * t;
        }
        TweenKind::Camera3D { from, to } => {
            nav.sphere_rotation_x = from.rx + (to.rx - from.rx) * t;
            nav.sphere_rotation_y = from.ry + (to.ry - from.ry) * t;
            nav.sphere_tilt = from.tilt + (to.tilt - from.tilt) * t;
            let wrapped = (from.heading + (to.heading - from.heading) * t).rem_euclid(TAU);
            nav.sphere_heading = if t >= 1.0 && (wrapped < 1e-4 || (TAU - wrapped) < 1e-4) {
                0.0
            } else {
                wrapped
            };
            nav.sphere_zoom = from.zoom + (to.zoom - from.zoom) * t;
            for i in 0..3 {
                nav.orbit_target[i] = from.target[i] + (to.target[i] - from.target[i]) * t;
            }
        }
    }
}

fn shortest_angle_target(from: f32, target: f32) -> f32 {
    let mut diff = (target - from + PI).rem_euclid(TAU) - PI;
    if diff <= -PI {
        diff += TAU;
    }
    from + diff
}
