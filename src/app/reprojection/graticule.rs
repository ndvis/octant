//! The graticule (`plans/PROJECTION_CHOICE_PLAN.md` phase 4): meridians and
//! parallels over a heatmap drawn in a display other than lon/lat, where
//! straight axes no longer apply. Its lines are lon/lat polylines drawn by a
//! coastline renderer of their own, so a GPU display projects them in the
//! vertex shader like the coastlines (a composed one through `coast.rs` on the
//! CPU). They cover the visible part at a step chosen by its span, and are
//! rebuilt only when that step or the snapped window changes. Labels:
//! `graticule_labels.rs`.

use std::sync::Arc;

use super::Reprojection;
use super::coast::{MAX_JUMP, project_line_list, world_width};
use super::graticule_window::{lon_limits, visible_key};
use crate::app::OctantApp;
use crate::app::pipeline::paint_layer::CanvasView;
use crate::data::crs::lut::GeoBounds;
use crate::plots::coastline::CoastlineDisplay;
use crate::plots::{CoastlineCallback, CoastlineRenderer, PlotType, expand_coastline_line_list};

/// Steps between lines, degrees, coarsest first.
pub(super) const STEPS: [f64; 12] = [
    30.0, 15.0, 10.0, 5.0, 2.0, 1.0, 0.5, 0.25, 0.1, 0.05, 0.02, 0.01,
];
/// The fewest lines across the visible span before a finer step is taken.
const MIN_LINES: f64 = 4.0;
/// Points per line (meridians curve in most displays).
pub(super) const LINE_SAMPLES: usize = 64;

/// The lines' step and the lon/lat window they cover, in steps (west, south,
/// east, north): rebuilt only when one changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraticuleKey {
    pub step_index: usize,
    pub window: [i64; 4],
}

impl GraticuleKey {
    /// The lines over the visible lon/lat box `visible`: the step from its
    /// span, the window snapped outward to whole steps plus one each side,
    /// kept within `lon_limits` and the poles.
    pub fn of(visible: GeoBounds) -> Self {
        let span = (visible.lon[1] - visible.lon[0]).max(visible.lat[1] - visible.lat[0]);
        let last = STEPS.len() - 1;
        let step_index = STEPS
            .iter()
            .position(|s| span / s >= MIN_LINES)
            .unwrap_or(last);
        let s = STEPS[step_index.min(last)];
        let lo = |v: f64, min: f64| ((v / s).floor() - 1.0).max(min / s) as i64;
        let hi = |v: f64, max: f64| ((v / s).ceil() + 1.0).min(max / s) as i64;
        let [west, east] = lon_limits(visible.lon);
        let window = [
            lo(visible.lon[0], west),
            lo(visible.lat[0], -90.0),
            hi(visible.lon[1], east),
            hi(visible.lat[1], 90.0),
        ];
        Self { step_index, window }
    }

    /// The step in degrees.
    pub fn step(self) -> f64 {
        STEPS.get(self.step_index).copied().unwrap_or(1.0)
    }

    /// The window's longitudes and latitudes in degrees.
    pub fn bounds(self) -> GeoBounds {
        let s = self.step();
        let [w, so, e, n] = self.window.map(|k| k as f64 * s);
        GeoBounds {
            lon: [w, e],
            lat: [so, n],
        }
    }

    /// The meridians' longitudes and the parallels' latitudes (poles left
    /// out: a line there is a point in most displays).
    pub fn lines(self) -> (impl Iterator<Item = f64>, impl Iterator<Item = f64>) {
        let s = self.step();
        let [w, so, e, n] = self.window;
        let lats = (so..=n)
            .map(move |k| k as f64 * s)
            .filter(|l| l.abs() < 90.0);
        ((w..=e).map(move |k| k as f64 * s), lats)
    }
}

/// Sample `k` of `LINE_SAMPLES` along `r`, ends included.
pub(super) fn line_point(r: [f64; 2], k: usize) -> f64 {
    r[0] + (r[1] - r[0]) * k as f64 / (LINE_SAMPLES - 1) as f64
}

/// The lines of `key` as NaN-separated lon/lat polylines (`swap_vertices`).
pub fn polylines(key: GraticuleKey) -> Vec<f32> {
    let b = key.bounds();
    let (meridians, parallels) = key.lines();
    let mut out = Vec::new();
    for lon in meridians {
        out.extend((0..LINE_SAMPLES).flat_map(|k| [lon as f32, line_point(b.lat, k) as f32]));
        out.extend([f32::NAN; 2]);
    }
    for lat in parallels {
        out.extend((0..LINE_SAMPLES).flat_map(|k| [line_point(b.lon, k) as f32, lat as f32]));
        out.extend([f32::NAN; 2]);
    }
    out
}

/// The graticule's renderer and what it holds.
#[derive(Default)]
pub struct Graticule {
    renderer: Option<Arc<CoastlineRenderer>>,
    /// The lines the renderer holds, and the display they were projected
    /// into on the CPU (`None`: lon/lat, projected by the GPU or not at all).
    shown: Option<(GraticuleKey, Option<Arc<str>>)>,
    /// This frame's visible key, set by `paint_graticule` before the labels
    /// (`draw_canvas_axes`) read it.
    pub(super) visible: Option<GraticuleKey>,
}

impl OctantApp {
    /// The reprojection of a heatmap drawn in a display other than lon/lat,
    /// with axes on: then the graticule replaces them.
    pub(crate) fn graticule_reprojection(&self, plot_type: PlotType) -> Option<&Reprojection> {
        let shown = plot_type == PlotType::Heatmap && self.layout.show_axes;
        self.base_reprojection()
            .filter(|r| shown && !r.mapping.lon_lat_display())
    }

    /// Draws the graticule's lines over the heatmap, rebuilding them when the
    /// view's step or window changes.
    pub(crate) fn paint_graticule(
        &mut self,
        ui: &egui::Ui,
        plot_type: PlotType,
        view: &CanvasView,
    ) {
        let key = self
            .graticule_reprojection(plot_type)
            .and_then(|r| visible_key(r, view.plot_rect, view.canvas_rect));
        self.graticule.visible = key;
        let Some(key) = key else {
            return;
        };
        if !self.layout.axis_style.graticule_grid {
            return;
        }
        let Some(r) = self.graticule_reprojection(plot_type) else {
            return;
        };
        let composed = r.mapping.composed();
        let display = match r.mapping.gpu() {
            Some(g) if !composed => CoastlineDisplay::gpu(g),
            _ => CoastlineDisplay::CPU,
        };
        let Some(renderer) = self.sync_graticule(key) else {
            return;
        };
        let (lon_min, lon_max, lat_min, lat_max) = self.coastline_bounds_2d();
        let stroke = crate::ui::axes::grid_stroke(ui.visuals());
        let callback = CoastlineCallback {
            renderer,
            pan: view.pan,
            zoom: view.zoom,
            crop_to_domain: true,
            aspect_scale: view.aspect_scale,
            // Unmultiplied: the pipeline's alpha blending multiplies by alpha.
            line_color: stroke
                .color
                .to_srgba_unmultiplied()
                .map(|c| f32::from(c) / 255.0),
            // Physical pixels, as egui draws the grid's points.
            line_width: stroke.width * ui.ctx().pixels_per_point(),
            display,
            rect: view.canvas_rect,
            lon_min,
            lon_max,
            lat_min,
            lat_max,
            slice: crate::plots::slice::SliceUniform::OFF,
        };
        let cb = eframe::egui_wgpu::Callback::new_paint_callback(view.canvas_rect, callback);
        ui.painter().add(cb);
    }

    /// The graticule renderer holding `key`'s lines, built or rewritten when
    /// they changed.
    fn sync_graticule(&mut self, key: GraticuleKey) -> Option<Arc<CoastlineRenderer>> {
        let rs = self.wgpu_render_state.as_ref()?;
        let r = self.layers.base.data.reprojection.ready.as_deref()?;
        let composed = r.mapping.composed();
        let projected = r.key.display.as_ref().filter(|_| composed);
        let state = &mut self.graticule;
        let same = state.shown.as_ref();
        if same.is_some_and(|(k, d)| *k == key && d.as_ref() == projected)
            && let Some(renderer) = &state.renderer
        {
            return Some(Arc::clone(renderer));
        }
        let stream = polylines(key);
        let line = match composed {
            true => {
                let jump = MAX_JUMP * world_width(r);
                let degrees = expand_coastline_line_list(&stream);
                project_line_list(&degrees, |o, a| r.mapping.display_xy(o, a), jump)
            }
            false => expand_coastline_line_list(&stream),
        };
        let renderer = state.renderer.get_or_insert_with(|| {
            Arc::new(CoastlineRenderer::new(&rs.device, rs.target_format, &[]))
        });
        renderer.swap_line_list(&rs.device, &rs.queue, &line);
        state.shown = Some((key, projected.cloned()));
        Some(Arc::clone(renderer))
    }
}

#[cfg(test)]
#[path = "graticule_tests.rs"]
mod tests;
