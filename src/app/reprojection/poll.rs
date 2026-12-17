//! When the base layer's heatmap is reprojected, building its table off the frame
//! and swapping its heatmap renderer when the table arrives or stops applying.

use std::sync::{Arc, mpsc};

use super::renderers::{coastline_for, rebuild_heatmaps, turn_heatmaps};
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

    /// The reprojection the base layer's surface is placed in the display through.
    pub(crate) fn surface_reprojection(&self) -> Option<&Reprojection> {
        let surface = self.layers.base.renderers.surface.as_ref();
        self.base_reprojection()
            .filter(|_| surface.is_some_and(|s| s.reprojected))
    }

    /// Brings the layers' reprojections in line with what they plot: the
    /// base layer's (`poll_base_reprojection`), shared by the overlays on its grid.
    pub(crate) fn poll_reprojection(&mut self, ctx: &egui::Context, plot_type: PlotType) {
        self.poll_custom_projection();
        self.poll_base_reprojection(ctx, plot_type);
        self.sync_overlay_reprojections();
        self.sync_volume_display();
        self.sync_point_cloud_display();
    }

    /// Brings the base layer's reprojection in line with what it plots: starts
    /// building a new one, takes one that arrived, or drops one no longer wanted,
    /// rebuilding the heatmap renderer when the one it draws through changes.
    fn poll_base_reprojection(&mut self, ctx: &egui::Context, plot_type: PlotType) {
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
                Some(centre) => turn_heatmaps(&self.layers.base, centre),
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

    /// The reprojection the base layer's plot needs: a heatmap, surface, sphere
    /// or volume (or point cloud) of one level on a regular grid, whose CRS resolved as
    /// projected or which is a lon/lat grid under a preset display, with known
    /// cell edges.
    pub(crate) fn wanted_reprojection(&self, plot_type: PlotType) -> Option<ReprojectionKey> {
        let base = &self.layers.base;
        let regular = match plot_type {
            PlotType::Volume | PlotType::PointCloud => self.volume_reprojectable(),
            _ => base.data.matrix.as_ref()?.grid.render_coord_mode() <= 1,
        };
        let one_level = base.data.pyramid.is_none() && !self.is_ome_dataset();
        let (proj4, geographic) = self.display_source(plot_type)?;
        let draws = self.display_projection.reprojects(plot_type, geographic);
        if !draws || !one_level || !regular {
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
    /// `plot_type` plot could be drawn through it: a projected CRS (a plot
    /// following the choice, `follows_choice`, or the sphere), or lon/lat data
    /// under one following the choice. Then the Projection choice applies.
    pub(crate) fn display_source(&self, plot_type: PlotType) -> Option<(Arc<str>, bool)> {
        if let Some(crs) = self.projected_crs(plot_type) {
            return Some((Arc::clone(&crs.proj4), false));
        }
        if !follows_choice(plot_type) || !self.plot_is_geographic() {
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
    /// could be drawn in lon/lat (one following the choice, or the sphere):
    /// then reprojection is offered.
    pub(crate) fn projected_crs(&self, plot_type: PlotType) -> Option<Arc<crate::data::crs::Crs>> {
        let base = &self.layers.base;
        let one_level = base.data.pyramid.is_none() && !self.is_ome_dataset();
        let curvilinear = base
            .data
            .matrix
            .as_ref()
            .is_some_and(|m| m.grid.render_coord_mode() > 1);
        if (!follows_choice(plot_type) && plot_type != PlotType::Sphere)
            || !one_level
            || curvilinear
        {
            return None;
        }
        let crs = self.layer_variable_info(LayerId::BASE)?.crs.as_ref()?;
        match resolve(crs) {
            Resolution::Ready(crs) if !crs.geographic => Some(crs),
            _ => None,
        }
    }

    /// Builds the base layer's heatmap and sphere again, through its
    /// reprojection if it has one.
    fn rebuild_base_heatmap(&mut self) {
        let Some(rs) = &self.wgpu_render_state else {
            return;
        };
        if self.layers.base.data.pyramid.is_some() {
            return;
        }
        rebuild_heatmaps(&mut self.layers.base, rs);
        let data = &self.layers.base.data;
        let sphere = self.layers.base.renderers.sphere.is_some();
        let Some(matrix) = data.matrix.as_ref().filter(|_| sphere) else {
            return;
        };
        if self.coastline_3d_renderer.is_some() {
            let mesh = data.mesh.as_ref().map_or(matrix, |g| &g.matrix);
            let reprojection = data.reprojection.ready.as_deref();
            let coast = coastline_for(rs, self.coastline_current_lod, mesh, reprojection);
            self.coastline_3d_renderer = Some(Arc::new(coast));
        }
    }
}

/// Whether `plot_type` is drawn in the Projection choice (the sphere is
/// always in its own globe).
pub(crate) fn follows_choice(plot_type: PlotType) -> bool {
    matches!(
        plot_type,
        PlotType::Heatmap | PlotType::Surface | PlotType::Volume | PlotType::PointCloud
    )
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
