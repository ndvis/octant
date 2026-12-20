//! The plot's table zoomed in: once the view rests past `MIN_ZOOM`, the base
//! heatmap (and overlays on its grid) draws through a small table of its own
//! over the visible part of the quad and a margin (its quad placed there
//! through `tile_bounds`), so cells land where the hover's exact mapping says,
//! however far past the global table's nodes. The global table comes back
//! when the view leaves that part or zooms out.

use std::sync::Arc;

use super::{DisplayTable, Reprojection};
use crate::app::OctantApp;
use crate::app::detail::settled;
use crate::app::pipeline::paint_layer::CanvasView;
use crate::plots::{HeatmapRenderer, PlotType};

/// Zoom from which a resting view gets a table of its own.
const MIN_ZOOM: f32 = 2.0;
/// Share of the visible span a view table covers beyond each side, so pans keep it.
const MARGIN: f32 = 0.5;
/// How many times wider than the view a view table may be before a finer one
/// is built for it.
const REFINE: f32 = 4.0;
/// The whole quad.
const FULL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// What the plot's table should become for a view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ViewTable {
    Keep,
    Global,
    /// A table over this part of the quad (`[u0, v0, u1, v1]`).
    Over([f32; 4]),
}

/// The plot's table for a view showing `visible` of the quad at `zoom`, its
/// quad now at `placed`; a table of its own only once the view `resting`.
pub(super) fn decide(placed: [f32; 4], visible: [f32; 4], zoom: f32, resting: bool) -> ViewTable {
    let own = placed != FULL;
    let reset = if own {
        ViewTable::Global
    } else {
        ViewTable::Keep
    };
    if visible[2] <= visible[0] || visible[3] <= visible[1] {
        return reset;
    }
    let holds = placed[0] <= visible[0]
        && placed[1] <= visible[1]
        && placed[2] >= visible[2]
        && placed[3] >= visible[3];
    if zoom < MIN_ZOOM || (own && !holds && !resting) {
        return reset;
    }
    let span = |b: [f32; 4]| (b[2] - b[0]).max(b[3] - b[1]);
    let coarse = span(placed) > REFINE * span(visible);
    let quad = widened(visible);
    // A table over the whole quad is the global one.
    if quad == FULL {
        return reset;
    }
    if resting && (!own || !holds || coarse) {
        return ViewTable::Over(quad);
    }
    ViewTable::Keep
}

/// `visible` with `MARGIN` of its span on each side, within the quad.
fn widened([u0, v0, u1, v1]: [f32; 4]) -> [f32; 4] {
    let (du, dv) = ((u1 - u0) * MARGIN, (v1 - v0) * MARGIN);
    [u0 - du, v0 - dv, u1 + du, v1 + dv].map(|t| t.clamp(0.0, 1.0))
}

impl OctantApp {
    /// Swaps the base heatmap's table, and those of the overlays drawn through
    /// the same reprojection, for one over the resting view, or back to the
    /// global one, as [`decide`] says for each. Returns the remaining settle
    /// wait when a view table is wanted once the view finishes resting.
    pub(crate) fn refresh_view_table(
        &mut self,
        plot_type: PlotType,
        view: &CanvasView,
        now: f64,
    ) -> Option<f64> {
        let reprojection = self.layers.base.data.reprojection.ready.clone();
        let (Some(r), Some(rs)) = (reprojection, &self.wgpu_render_state) else {
            return None;
        };
        if plot_type != PlotType::Heatmap {
            return None;
        }
        let (u, v) = crate::data::ViewportResampler::compute_visible_data_bounds(
            view.pan,
            view.zoom,
            view.aspect_scale,
        );
        let visible = [u.0, v.0, u.1, v.1].map(|t| t.clamp(0.0, 1.0) as f32);
        let (resting, wait) = if self.view.nav.view_interacting {
            self.layers.base.data.reprojection.view_seen = None;
            (false, None)
        } else {
            match settled(
                &mut self.layers.base.data.reprojection.view_seen,
                visible,
                now,
            ) {
                None => (true, None),
                Some(w) => (false, Some(w)),
            }
        };
        // Built once for every layer sharing the base's reprojection.
        let mut cache = self.layers.base.data.reprojection.view.take();
        let mut wants = false;
        for layer in self.layers.iter() {
            let shares =
                (layer.data.reprojection.ready.as_ref()).is_some_and(|l| Arc::ptr_eq(l, &r));
            let renderer = layer.renderers.heatmap.as_deref();
            if let Some(renderer) = renderer.filter(|h| shares && h.is_reprojected()) {
                let at = (visible, view.zoom, resting);
                wants |= apply_view_table(renderer, &r, &rs.queue, at, &mut cache);
            }
        }
        self.layers.base.data.reprojection.view = cache;
        wait.filter(|_| wants)
    }
}

/// One heatmap drawn through `r`: its table over the view `(visible, zoom,
/// resting)`, or back to the global one, as [`decide`] says; `cache` keeps the
/// view table built for the first heatmap. Whether it wants a view table once
/// the view finishes resting.
fn apply_view_table(
    renderer: &HeatmapRenderer,
    r: &Reprojection,
    queue: &wgpu::Queue,
    (visible, zoom, resting): ([f32; 4], f32, bool),
    cache: &mut Option<([f32; 4], DisplayTable)>,
) -> bool {
    let placed = renderer.tile_bounds();
    let quad = match decide(placed, visible, zoom, resting) {
        ViewTable::Keep => {
            return !resting && matches!(decide(placed, visible, zoom, true), ViewTable::Over(_));
        }
        ViewTable::Global => {
            global(renderer, r, queue);
            return false;
        }
        ViewTable::Over(quad) => quad,
    };
    if cache.as_ref().is_none_or(|(q, _)| *q != quad) {
        *cache = r.table_over(quad, r.key.edges).map(|t| (quad, t));
    }
    match cache.as_ref() {
        Some((_, t)) if renderer.update_table(queue, &t.as_heatmap()) => {
            renderer.set_tile_bounds(quad);
        }
        _ => global(renderer, r, queue),
    }
    false
}

/// `renderer` back on `r`'s global table, over the whole quad.
pub(super) fn global(renderer: &HeatmapRenderer, r: &Reprojection, queue: &wgpu::Queue) {
    if renderer.tile_bounds() == FULL {
        return;
    }
    if renderer.update_table(queue, &r.table.as_heatmap()) {
        renderer.set_tile_bounds(FULL);
    }
}
