//! When the base layer's heatmap is reprojected, building its table off the frame
//! and swapping its heatmap renderer when the table arrives or stops applying.

use std::sync::{Arc, mpsc};

use eframe::egui_wgpu::RenderState;

use super::{DataEdges, NODES, Reprojection, ReprojectionKey, ReprojectionSlot};
use crate::app::OctantApp;
use crate::app::layers::LayerId;
use crate::data::MatrixData;
use crate::data::crs::{Resolution, resolve};
use crate::plots::{HeatmapRenderer, PlotType};

impl OctantApp {
    /// The reprojection the base layer's heatmap draws through.
    pub(crate) fn base_reprojection(&self) -> Option<&Reprojection> {
        self.layers.base.data.reprojection.ready.as_deref()
    }

    /// Brings the base layer's reprojection in line with what it plots: starts
    /// building a new one, takes one that arrived, or drops one no longer wanted,
    /// rebuilding the heatmap renderer when the one it draws through changes.
    pub(crate) fn poll_reprojection(&mut self, ctx: &egui::Context, plot_type: PlotType) {
        let wanted = self.wanted_reprojection(plot_type);
        let slot = &mut self.layers.base.data.reprojection;
        let current = slot.ready.as_ref().map(|r| &r.key);
        if current == wanted.as_ref() {
            return;
        }
        slot.view = None;
        slot.view_seen = None;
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

    /// The reprojection the base layer's plot needs: a heatmap of one level on a
    /// regular grid, whose CRS resolved as projected, with known cell edges.
    pub(crate) fn wanted_reprojection(&self, plot_type: PlotType) -> Option<ReprojectionKey> {
        if !self.reproject {
            return None;
        }
        let crs = self.projected_crs(plot_type)?;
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
        (spans && finite).then(|| ReprojectionKey {
            proj4: Arc::clone(&crs.proj4),
            edges,
        })
    }

    /// The base layer's CRS when it resolves as projected and a `plot_type` plot
    /// can be drawn in lon/lat (one-level regular heatmap): then reprojection is offered.
    pub(crate) fn projected_crs(&self, plot_type: PlotType) -> Option<Arc<crate::data::crs::Crs>> {
        let base = &self.layers.base;
        let grid = &base.data.matrix.as_ref()?.grid;
        let one_level = base.data.pyramid.is_none() && !self.is_ome_dataset();
        if plot_type != PlotType::Heatmap || !one_level || grid.render_coord_mode() > 1 {
            return None;
        }
        let crs = self.layer_variable_info(LayerId::BASE)?.crs.as_ref()?;
        match resolve(crs) {
            Resolution::Ready(crs) if !crs.geographic => Some(crs),
            _ => None,
        }
    }

    /// Builds the base layer's heatmap again, through its reprojection if it has one.
    fn rebuild_base_heatmap(&mut self) {
        let Some(rs) = &self.wgpu_render_state else {
            return;
        };
        let data = &self.layers.base.data;
        if data.pyramid.is_some() {
            return;
        }
        let Some(matrix) = data.matrix.as_ref() else {
            return;
        };
        let heatmap = heatmap_for(rs, matrix, data.reprojection.ready.as_deref());
        let renderers = &mut self.layers.base.renderers;
        renderers.heatmap = Some(Arc::new(heatmap));
        // Its table changed: the next tile makes a detail renderer over the new one.
        renderers.detail = None;
    }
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

/// A heatmap renderer of `matrix`, drawn through `reprojection` when given.
pub(crate) fn heatmap_for(
    rs: &RenderState,
    matrix: &MatrixData,
    reprojection: Option<&Reprojection>,
) -> HeatmapRenderer {
    let (device, format) = (&rs.device, rs.target_format);
    let (values, w, h) = (&matrix.values, matrix.width, matrix.height);
    match reprojection {
        Some(r) => {
            HeatmapRenderer::new_reprojected(device, format, values, [w, h], &r.table.as_heatmap())
        }
        None => {
            let (cx, cy) = (matrix.grid.coords_x(), matrix.grid.coords_y());
            HeatmapRenderer::new_with_coords(device, format, values, w, h, cx, cy)
        }
    }
}
