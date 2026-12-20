//! Which load the plotted points need next: the first batches, another colour or size
//! attribute, or the batches a settled view adds (COPC).

use crate::app::layers::points_state::{PointsState, PointsWant, RefineView};
use crate::app::{OctantApp, PointsPlotConfig};
use crate::data::points::PointViewQuery;
use crate::data::points_job::{BatchRef, Fields, PointJob};
use crate::plots::PlotType;

impl OctantApp {
    /// The load the plotted points need now, unless one runs or the settings failed before.
    pub(super) fn next_point_job(&self, ctx: &egui::Context) -> Option<(PointJob, PointsWant)> {
        let state = self.layers.base.data.scattered.as_ref()?;
        if state.is_loading {
            return None;
        }
        let cfg = &self.view.plot_configs.points;
        // Attributes another file had fall back: its colour to `Z`, its size to none.
        let has = |a: &String| state.attributes.is_empty() || state.attributes.contains(a);
        let color = if has(&cfg.color_by) {
            cfg.color_by.as_str()
        } else {
            PointsPlotConfig::DEFAULT_COLOR_BY
        };
        let size = cfg.size_by.as_ref().filter(|s| has(s)).map(String::as_str);
        let budget = cfg.point_budget;
        // A failed load waits for other settings; refinement still follows the view.
        let failed = (state.failed.as_ref()).is_some_and(|w| w.is(color, size, budget));
        let want = PointsWant {
            fields: Fields {
                color: color.to_owned(),
                size: size.map(str::to_owned),
            },
            budget,
        };
        match state.loaded.as_ref().filter(|l| l.budget == budget) {
            None => {
                let fields = want.fields.clone();
                (!failed).then_some((PointJob::Initial { fields, budget }, want))
            }
            Some(loaded) => match column_job(state, loaded, color, size) {
                Some(job) if !failed => Some((job, want)),
                _ => self.refine_job(ctx, state, loaded),
            },
        }
    }

    /// The COPC refinement a settled, changed view needs.
    fn refine_job(
        &self,
        ctx: &egui::Context,
        state: &PointsState,
        loaded: &PointsWant,
    ) -> Option<(PointJob, PointsWant)> {
        let view = self.refine_view()?;
        if !state.refinable || state.last_refine_view == Some(view) || !state.needs_refinement() {
            return None;
        }
        let job = PointJob::Refine {
            loaded: state.loaded_ids.clone(),
            view: self.point_view_query(ctx, state),
            budget: loaded.budget,
            fields: loaded.fields.clone(),
        };
        Some((job, loaded.clone()))
    }

    /// The camera to refine for, unless it is moving.
    pub(super) fn refine_view(&self) -> Option<RefineView> {
        let nav = &self.view.nav;
        let view = (
            nav.sphere_rotation_x,
            nav.sphere_rotation_y,
            nav.sphere_zoom,
            nav.orbit_target,
        );
        (!nav.view_interacting).then_some(view)
    }

    /// What a refinement needs of the view: the camera, the scene, the pixel size.
    fn point_view_query(&self, ctx: &egui::Context, state: &PointsState) -> PointViewQuery {
        let [cw, ch] = self.ui.layout.canvas_px;
        let aspect = (cw.max(1) as f32 / ch.max(1) as f32).max(0.1);
        // `canvas_px` is physical: per logical pixel, so HiDPI screens load no more points.
        let height_points = f64::from(ch.max(1)) / f64::from(ctx.pixels_per_point().max(0.5));
        PointViewQuery {
            camera: self
                .view
                .nav
                .orbit_camera(PlotType::Points, aspect)
                .to_point_camera(),
            scene: state.scene(self.view.plot_configs.points.vertical_exaggeration),
            pixel_at_unit_distance: 2.0
                / (f64::from(crate::plots::camera::FOV_SCALE) * height_points),
        }
    }
}

/// Another colour or size column for the loaded batches, when the settings ask for one.
fn column_job(
    state: &PointsState,
    loaded: &PointsWant,
    color: &str,
    size: Option<&str>,
) -> Option<PointJob> {
    let batches = || state.batches.iter().map(BatchRef::of).collect();
    if loaded.fields.color != color {
        let var = color.to_owned();
        return Some(PointJob::Color {
            batches: batches(),
            var,
        });
    }
    let var = size.filter(|s| loaded.fields.size.as_deref() != Some(*s))?;
    let var = var.to_owned();
    Some(PointJob::Size {
        batches: batches(),
        var,
    })
}
