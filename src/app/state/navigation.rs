//! Viewport pan, zoom, and 3D camera navigation state.

use super::camera_motion::CameraMotion;
use crate::plots::PlotType;
use crate::plots::camera::{self, OrbitCamera};
use crate::plots::quat::Quat;

/// How far 2D plots zoom in: 50 screen pixels per plotted cell at most.
pub const MAX_ZOOM: f32 = 50.0;

#[derive(Clone, Debug, PartialEq)]
pub struct NavigationState {
    pub heatmap_zoom: f32,
    pub heatmap_pan: egui::Vec2,
    /// How far the heatmap may zoom in: farther over a coarse level of a
    /// multiscale variable, so its finest level can fill the screen
    /// (`OctantApp::heatmap_max_zoom`, set every frame by `render_canvas`).
    pub heatmap_max_zoom: f32,
    pub line_zoom: f32,
    pub line_pan: egui::Vec2,
    pub sphere_rotation_y: f32,
    pub sphere_rotation_x: f32,
    /// Surface tilt angle on the 3D globe (`0.0` = nadir, up to `MAX_SPHERE_TILT`).
    pub sphere_tilt: f32,
    /// Local compass heading / rotation axis angle on the 3D globe (radians).
    pub sphere_heading: f32,
    pub sphere_auto_rotate: bool,
    /// The 3D camera's distance from `orbit_target`.
    pub sphere_zoom: f32,
    /// The point the 3D camera looks at and orbits, moved by panning (the
    /// sphere always looks at its center).
    pub orbit_target: [f32; 3],
    /// Whether the user is rotating or zooming this frame: volumes render
    /// at reduced resolution until it settles.
    pub view_interacting: bool,
    /// The visible part of the heatmap's plotted quad as fractions, `u` left
    /// to right and `v` top to bottom (recorded every frame by
    /// `render_canvas`; share links write it).
    pub visible_uv: QuadWindow,
    /// A window the heatmap shows once it draws its plot (`SetView`), applied
    /// by `render_canvas`, which knows the canvas.
    pub pending_view: Option<PendingView>,
    /// Smooth camera motion state (release inertia, damped scroll zoom, transitions).
    pub motion: CameraMotion,
}

/// A part of the plotted quad: `u` and `v` fractions.
pub type QuadWindow = ((f64, f64), (f64, f64));

/// A window waiting for its plot: dropped when another plot shows first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PendingView {
    pub window: QuadWindow,
    /// The plotted selection's `metadata_generation` and variable.
    pub plot: (u64, usize),
}

impl Default for NavigationState {
    fn default() -> Self {
        Self {
            heatmap_zoom: 1.0,
            heatmap_pan: egui::Vec2::ZERO,
            heatmap_max_zoom: MAX_ZOOM,
            line_zoom: 1.0,
            line_pan: egui::Vec2::ZERO,
            sphere_rotation_y: 0.0,
            sphere_rotation_x: 0.25,
            sphere_tilt: 0.0,
            sphere_heading: 0.0,
            sphere_auto_rotate: false,
            sphere_zoom: camera::DEFAULT_DISTANCE,
            orbit_target: [0.0; 3],
            view_interacting: false,
            visible_uv: ((0.0, 1.0), (0.0, 1.0)),
            pending_view: None,
            motion: CameraMotion::default(),
        }
    }
}

impl NavigationState {
    /// Sets how far the heatmap may zoom in, zooming out about the canvas
    /// center to `max` when it is past it.
    pub fn limit_heatmap_zoom(&mut self, max: f32) {
        self.heatmap_max_zoom = max;
        if self.heatmap_zoom > max {
            self.heatmap_pan *= max / self.heatmap_zoom;
            self.heatmap_zoom = max;
        }
    }

    pub fn reset_heatmap(&mut self) {
        self.motion.cancel();
        self.heatmap_zoom = 1.0;
        self.heatmap_pan = egui::Vec2::ZERO;
    }

    pub fn reset_line(&mut self) {
        self.motion.cancel();
        self.line_zoom = 1.0;
        self.line_pan = egui::Vec2::ZERO;
    }

    pub fn reset_3d_camera(&mut self) {
        self.motion.cancel();
        self.sphere_rotation_x = 0.25;
        self.sphere_rotation_y = 0.0;
        self.sphere_tilt = 0.0;
        self.sphere_heading = 0.0;
        self.sphere_zoom = camera::DEFAULT_DISTANCE;
        self.orbit_target = [0.0; 3];
    }

    /// The camera's distance from its target (the globe's center for the
    /// sphere), clamped to how close and far `plot_type` comes.
    pub fn orbit_distance(&self, plot_type: PlotType) -> f32 {
        self.sphere_zoom
            .clamp(camera::min_distance(plot_type), camera::MAX_DISTANCE)
    }

    /// Turns the globe's heading by `radians`, kept within [0, 2π).
    pub fn turn_heading(&mut self, radians: f32) {
        self.sphere_heading = (self.sphere_heading + radians).rem_euclid(std::f32::consts::TAU);
    }

    /// The camera `plot_type` draws with on a canvas `aspect` wide per unit
    /// of height.
    pub fn orbit_camera(&self, plot_type: PlotType, aspect: f32) -> OrbitCamera {
        let aspect = aspect.max(0.01);
        let distance = self.orbit_distance(plot_type);
        if plot_type == PlotType::Sphere
            && (self.sphere_tilt.abs() > 1e-5 || self.sphere_heading.abs() > 1e-5)
        {
            let q_base = Quat::from_turntable(self.sphere_rotation_x, self.sphere_rotation_y);
            let focus = q_base.to_mat3_rows()[2];
            let q_heading = Quat::from_axis_angle([0.0, 0.0, 1.0], self.sphere_heading);
            let q_tilt = Quat::from_axis_angle([1.0, 0.0, 0.0], -self.sphere_tilt);
            return OrbitCamera {
                rotation_x: self.sphere_rotation_x,
                rotation_y: self.sphere_rotation_y,
                orientation: Some((q_tilt * q_heading * q_base).normalize()),
                distance: (distance - 1.0).max(1e-3),
                target: focus,
                aspect,
            };
        }
        let sphere = plot_type == PlotType::Sphere;
        OrbitCamera {
            rotation_x: self.sphere_rotation_x,
            rotation_y: self.sphere_rotation_y,
            orientation: None,
            distance,
            target: if sphere { [0.0; 3] } else { self.orbit_target },
            aspect,
        }
    }
}
