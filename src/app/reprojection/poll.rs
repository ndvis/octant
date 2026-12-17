//! When the base layer's heatmap is reprojected, building its table off the frame
//! and swapping its heatmap renderer when the table arrives or stops applying.

use std::sync::{Arc, mpsc};

use super::renderers::{coastline_for, heatmap_for, sphere_for};
use super::{DataEdges, DisplayProjection, NODES, Reprojection, ReprojectionKey, ReprojectionSlot};
use crate::app::OctantApp;
use crate::app::layers::LayerId;
use crate::data::crs::{Resolution, resolve};
use crate::plots::PlotType;

impl OctantApp {
    /// The reprojection the base layer's heatmap draws through.
    pub(crate) fn base_reprojection(&self) -> Option<&Reprojection> {
        self.layers.base.data.reprojection.ready.as_deref()
    }

    /// The reprojection the base layer's sphere places its cells through.
    pub(crate) fn sphere_reprojection(&self) -> Option<&Reprojection> {
        let sphere = self.layers.base.renderers.sphere.as_ref();
        self.base_reprojection()
            .filter(|_| sphere.is_some_and(|s| s.reprojected))
    }

    /// Brings the base layer's reprojection in line with what it plots: starts
    /// building a new one, takes one that arrived, or drops one no longer wanted,
    /// rebuilding the heatmap renderer when the one it draws through changes.
    pub(crate) fn poll_reprojection(&mut self, ctx: &egui::Context, plot_type: PlotType) {
        self.poll_custom_projection();
        let wanted = self.wanted_reprojection(plot_type);
        let slot = &mut self.layers.base.data.reprojection;
        let current = slot.ready.as_ref().map(|r| &r.key);
        if current == wanted.as_ref() {
            return;
        }
        slot.view = None;
        slot.view_seen = None;
        // Another GPU display (or lon/lat) of the same data keeps the table.
        let moved = (slot.ready.as_deref()).zip(wanted.as_ref());
        if let Some(r) = moved.and_then(|(r, key)| r.with_display(key)) {
            let turned = slot.ready.as_deref().and_then(|old| old.turned_to(&r));
            slot.ready = Some(Arc::new(r));
            match turned {
                Some(centre) => self.turn_base_heatmap(centre),
                None => self.rebuild_base_heatmap(),
            }
            return;
        }
        let mut changed = slot.ready.take().is_some();
        if let Some(key) = wanted {
            changed |= advance(slot, key, ctx);
        } else {
            slot.pending = None;
        }
        if changed {
            self.rebuild_base_heatmap();
        }
    }

    /// The reprojection the base layer's plot needs: a heatmap or sphere of one
    /// level on a regular grid, whose CRS resolved as projected or which is a
    /// lon/lat grid under a preset display, with known cell edges.
    pub(crate) fn wanted_reprojection(&self, plot_type: PlotType) -> Option<ReprojectionKey> {
        let base = &self.layers.base;
        let grid = &base.data.matrix.as_ref()?.grid;
        let one_level = base.data.pyramid.is_none() && !self.is_ome_dataset();
        let (proj4, geographic) = self.display_source(plot_type)?;
        let draws = self.display_projection.reprojects(plot_type, geographic);
        if !draws || !one_level || grid.render_coord_mode() > 1 {
            return None;
        }
        let (x0, x1) = self.plotted_cell_edges(self.get_spatial_dim_index(0))?;
        let (y0, y1) = self.plotted_cell_edges(self.get_spatial_dim_index(1))?;
        let edges = DataEdges {
            left: x0.min(x1),
            right: x0.max(x1),
            top: y0.max(y1),
            bottom: y0.min(y1),
        };
        let spans = edges.right > edges.left && edges.top > edges.bottom;
        let finite = [x0, x1, y0, y1].iter().all(|v| v.is_finite());
        let degrees = !geographic || in_degrees(edges);
        let display = match &self.display_projection {
            _ if plot_type == PlotType::Sphere => None,
            DisplayProjection::Orthographic => Some(Arc::clone(&self.orthographic.proj4)),
            other => other.proj4(),
        };
        (spans && finite && degrees).then_some(ReprojectionKey {
            proj4,
            edges,
            display,
            geographic,
        })
    }

    /// The base layer's proj string and whether it is lon/lat, when a
    /// `plot_type` plot could be drawn through it: a projected CRS (heatmap or
    /// sphere), or lon/lat data under a heatmap. Then the Projection choice applies.
    pub(crate) fn display_source(&self, plot_type: PlotType) -> Option<(Arc<str>, bool)> {
        if let Some(crs) = self.projected_crs(plot_type) {
            return Some((Arc::clone(&crs.proj4), false));
        }
        if plot_type != PlotType::Heatmap || !self.plot_is_geographic() {
            return None;
        }
        let crs = self.layer_variable_info(LayerId::BASE)?.crs.as_ref();
        let proj4 = match crs.map(resolve) {
            Some(Resolution::Ready(crs)) => Arc::clone(&crs.proj4),
            _ => Arc::from(WGS84),
        };
        Some((proj4, true))
    }

    /// The base layer's CRS when it resolves as projected and a `plot_type` plot
    /// can be drawn in lon/lat (one-level regular heatmap or sphere): then reprojection is offered.
    pub(crate) fn projected_crs(&self, plot_type: PlotType) -> Option<Arc<crate::data::crs::Crs>> {
        let base = &self.layers.base;
        let grid = &base.data.matrix.as_ref()?.grid;
        let one_level = base.data.pyramid.is_none() && !self.is_ome_dataset();
        if !matches!(plot_type, PlotType::Heatmap | PlotType::Sphere)
            || !one_level
            || grid.render_coord_mode() > 1
        {
            return None;
        }
        let crs = self.layer_variable_info(LayerId::BASE)?.crs.as_ref()?;
        match resolve(crs) {
            Resolution::Ready(crs) if !crs.geographic => Some(crs),
            _ => None,
        }
    }

    /// Turns the base layer's heatmaps (whole and detail) to another display
    /// centre, nothing else of theirs changed.
    fn turn_base_heatmap(&self, centre: [f32; 2]) {
        let renderers = &self.layers.base.renderers;
        for heatmap in [&renderers.heatmap, &renderers.detail]
            .into_iter()
            .flatten()
        {
            heatmap.set_display_centre(centre);
        }
    }

    /// Builds the base layer's heatmap and sphere again, through its
    /// reprojection if it has one.
    fn rebuild_base_heatmap(&mut self) {
        let Some(rs) = &self.wgpu_render_state else {
            return;
        };
        let (data, renderers) = (&self.layers.base.data, &mut self.layers.base.renderers);
        if data.pyramid.is_some() {
            return;
        }
        let Some(matrix) = data.matrix.as_ref() else {
            return;
        };
        let reprojection = data.reprojection.ready.as_deref();
        renderers.heatmap = Some(Arc::new(heatmap_for(rs, matrix, reprojection)));
        if renderers.sphere.is_some() {
            let mesh = data.mesh.as_ref().map_or(matrix, |g| &g.matrix);
            renderers.sphere = Some(Arc::new(sphere_for(rs, mesh, reprojection)));
            if self.coastline_3d_renderer.is_some() {
                let coast = coastline_for(rs, self.coastline_current_lod, mesh, reprojection);
                self.coastline_3d_renderer = Some(Arc::new(coast));
            }
        }
        // Its table changed: the next tile makes detail renderers over the new one.
        renderers.detail = None;
        renderers.detail_sphere = None;
    }
}

/// Lon/lat of data without a CRS.
const WGS84: &str = "+proj=longlat +datum=WGS84 +no_defs";

/// Whether `edges` can be longitudes and latitudes in degrees (a cell's half
/// width past the globe allowed).
fn in_degrees(e: DataEdges) -> bool {
    e.left >= -181.0
        && e.right <= 361.0
        && e.right - e.left <= 361.0
        && e.bottom >= -91.0
        && e.top <= 91.0
}

/// Moves `slot` towards `key`: takes its finished build, or starts one. Returns
/// whether it now has a reprojection to draw.
pub(super) fn advance(
    slot: &mut ReprojectionSlot,
    key: ReprojectionKey,
    ctx: &egui::Context,
) -> bool {
    if slot.failed.as_ref() == Some(&key) {
        return false;
    }
    let Some((pending, rx)) = slot.pending.as_ref().filter(|(k, _)| *k == key) else {
        slot.pending = Some((key.clone(), spawn(key, ctx)));
        return false;
    };
    let answer = match rx.try_recv() {
        Err(mpsc::TryRecvError::Empty) => return false,
        Ok(answer) => answer,
        Err(mpsc::TryRecvError::Disconnected) => None,
    };
    let key = pending.clone();
    slot.pending = None;
    match answer {
        Some(reprojection) => slot.ready = Some(Arc::new(reprojection)),
        None => {
            log::warn!("No lon/lat for the data in {}", key.proj4);
            if let Some(display) = &key.display {
                use crate::i18n::{SettingsKey as K, tr};
                use crate::ui::toast::{Severity, report};
                report(Severity::Warning, tr(K::ProjectionCustomFailed), &**display);
            }
            slot.failed = Some(key);
        }
    }
    slot.ready.is_some()
}

/// Builds `key`'s reprojection off the frame (inline in the browser), waking the
/// frame when it is done.
fn spawn(key: ReprojectionKey, ctx: &egui::Context) -> mpsc::Receiver<Option<Reprojection>> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    crate::utils::executor::TaskExecutor::spawn_background(move || {
        tx.send(Reprojection::build(key, NODES)).ok();
        ctx.request_repaint();
    });
    rx
}
