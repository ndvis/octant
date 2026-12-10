//! COPC view refinement: the octree nodes the view needs (in it, and whose points lie at
//! least a pixel apart on screen), what to add this step and what to drop.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::data::blocks::BlockStoreError;
use crate::data::points::{PointRefinement, PointViewQuery};
use crate::data::points_job::Fields;

use super::copc::{CopcHierarchy, CopcInfo, HierarchyEntry, VoxelKey};
use super::store::LasBlockStore;

/// Points one refinement step adds at most, so a step decodes in parallel in a fraction of a
/// second and the view fills in a few steps.
const REFINE_STEP_POINTS: usize = 2_000_000;

/// Finer nodes load until their points would lie closer than this on screen (logical
/// pixels): about one point per pixel, as the sphere's mesh budget keeps about one cell.
const MIN_NODE_SPACING_PX: f64 = 1.0;

impl LasBlockStore {
    pub(super) fn refine(
        &self,
        loaded_ids: &BTreeSet<u64>,
        view: &PointViewQuery,
        budget: usize,
        fields: &Fields,
    ) -> Result<PointRefinement, BlockStoreError> {
        let Some(info) = &self.header().copc_info else {
            return Ok(PointRefinement::default());
        };
        let hier = self.copc_hierarchy_in_view(info, view)?;
        let candidates = wanted_nodes(&hier, info, view);
        let (desired, to_add) = choose(candidates, loaded_ids, budget);
        let evicted_ids = loaded_ids.difference(&desired).copied().collect();
        if to_add.is_empty() {
            return Ok(PointRefinement {
                added: Vec::new(),
                evicted_ids,
            });
        }
        let pair = self.resolve_fields(&fields.color, fields.size.as_deref())?;
        let added = self.decode_copc_entries(info, &to_add, pair)?;
        Ok(PointRefinement { added, evicted_ids })
    }

    /// The COPC hierarchy with the pending pages read whose nodes the view could want (in it,
    /// points far enough apart), and theirs in turn.
    fn copc_hierarchy_in_view(
        &self,
        info: &CopcInfo,
        view: &PointViewQuery,
    ) -> Result<Arc<CopcHierarchy>, String> {
        let eye = view.scene.to_world(view.camera.eye());
        let want = |e: &HierarchyEntry| node_wanted(e.key, info, view, eye).is_some();
        let cell = self.copc_cell();
        if let Some(hier) = cell.read().unwrap_or_else(|p| p.into_inner()).as_ref()
            && !hier.pending_pages.values().any(want)
        {
            return Ok(hier.clone());
        }
        let mut guard = cell.write().unwrap_or_else(|p| p.into_inner());
        let Some(hier) = guard.as_mut() else {
            return Err("Not a COPC file".into());
        };
        Arc::make_mut(hier).expand_pages_where(self.source().as_ref(), want)?;
        Ok(hier.clone())
    }
}

/// The nodes in view whose points lie at least `MIN_NODE_SPACING_PX` apart on screen (and
/// the root, the overview), most spread out first.
fn wanted_nodes(
    hier: &CopcHierarchy,
    info: &CopcInfo,
    view: &PointViewQuery,
) -> Vec<(f64, HierarchyEntry)> {
    let eye = view.scene.to_world(view.camera.eye());
    let mut candidates: Vec<(f64, HierarchyEntry)> = (hier.nodes.values())
        .filter_map(|e| Some((node_wanted(e.key, info, view, eye)?, *e)))
        .collect();
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    candidates
}

/// The node's point spacing on screen in logical pixels (infinite for the root), when it is
/// in view and at least `MIN_NODE_SPACING_PX`; `None` when the view does not want it.
fn node_wanted(
    key: VoxelKey,
    info: &CopcInfo,
    view: &PointViewQuery,
    eye: [f64; 3],
) -> Option<f64> {
    if key.level == 0 {
        return Some(f64::INFINITY);
    }
    let (bmin, bmax) = key.bounds(info);
    if !node_in_view(bmin, bmax, view) {
        return None;
    }
    let dist = (0..3)
        .map(|i| 0.5 * (bmin[i] + bmax[i]) - eye[i])
        .map(|d| d * d)
        .sum::<f64>()
        .sqrt()
        .max(1.0);
    let spacing_px = key.spacing(info) / (dist * view.pixel_at_unit_distance.max(1e-9));
    (spacing_px >= MIN_NODE_SPACING_PX).then_some(spacing_px)
}

/// The node ids to keep within `budget` points, and the ones of them to load this step.
fn choose(
    candidates: Vec<(f64, HierarchyEntry)>,
    loaded_ids: &BTreeSet<u64>,
    budget: usize,
) -> (BTreeSet<u64>, Vec<HierarchyEntry>) {
    let mut desired = BTreeSet::new();
    let mut to_add = Vec::new();
    let (mut step_pts, mut total_pts) = (0usize, 0usize);
    for (_, entry) in candidates {
        let Some(id) = entry.key.packed() else {
            continue;
        };
        let pts = entry.point_count_usize();
        if total_pts > 0 && total_pts.saturating_add(pts) > budget {
            continue;
        }
        desired.insert(id);
        total_pts = total_pts.saturating_add(pts);
        if !loaded_ids.contains(&id) && step_pts < REFINE_STEP_POINTS {
            step_pts = step_pts.saturating_add(pts);
            to_add.push(entry);
        }
    }
    (desired, to_add)
}

/// Whether a world-space box `(bmin, bmax)` reaches into the camera's view.
fn node_in_view(bmin: [f64; 3], bmax: [f64; 3], view: &PointViewQuery) -> bool {
    let (s0, s1) = (view.scene.to_scene(bmin), view.scene.to_scene(bmax));
    let lo = [0, 1, 2].map(|i| s0[i].min(s1[i]));
    let hi = [0, 1, 2].map(|i| s0[i].max(s1[i]));
    let eye = view.camera.eye();
    if (0..3).all(|i| eye[i] >= lo[i] && eye[i] <= hi[i]) {
        return true;
    }
    let mut ndc_lo = [f32::INFINITY; 2];
    let mut ndc_hi = [f32::NEG_INFINITY; 2];
    for corner in 0..8 {
        let pick = |axis: usize| {
            if corner >> axis & 1 == 0 {
                lo[axis]
            } else {
                hi[axis]
            }
        };
        if let Some(ndc) = view.camera.project([pick(0), pick(1), pick(2)]) {
            for k in 0..2 {
                ndc_lo[k] = ndc_lo[k].min(ndc[k]);
                ndc_hi[k] = ndc_hi[k].max(ndc[k]);
            }
        }
    }
    // A little past the screen's edge: points straddling it are drawn too.
    (0..2).all(|k| ndc_hi[k] >= -1.15 && ndc_lo[k] <= 1.15)
}
