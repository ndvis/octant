//! `PointBatchSource` for `LasBlockStore`: the first batches (COPC's top levels, or chunks
//! spread over a plain file), attribute reloads, and one batch from its chunk.

use std::collections::BTreeSet;

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use crate::data::blocks::BlockStoreError;
use crate::data::points::{
    BatchColorUpdate, BatchColumnUpdate, PointBatch, PointBatchLocator, PointBatchSource,
    PointHoverDetails, PointRefinement, PointViewQuery,
};
use crate::data::points_job::{BatchRef, Fields};

use super::attributes::LasField;
use super::chunks::select_strided_chunks;
use super::copc::{CopcInfo, HierarchyEntry};
use super::records::{Column, NodeRef};
use super::store::LasBlockStore;

/// Points a COPC file loads first; refinement adds what the view needs up to the budget.
const INITIAL_COPC_POINTS: usize = 2_000_000;

impl PointBatchSource for LasBlockStore {
    fn point_bounds(&self) -> ([f64; 3], [f64; 3]) {
        (self.header().bbox_min, self.header().bbox_max)
    }

    fn total_points(&self) -> u64 {
        self.header().point_count
    }

    fn load_initial_batches(
        &self,
        color_var: &str,
        size_var: Option<&str>,
        budget: usize,
    ) -> Result<Vec<PointBatch>, BlockStoreError> {
        let fields = self.resolve_fields(color_var, size_var)?;
        if let Some(info) = &self.header().copc_info {
            let hier = self.copc_hierarchy(Some(3))?;
            let entries = hier.select_by_budget(budget.min(INITIAL_COPC_POINTS));
            return self.decode_copc_entries(info, &entries, fields);
        }
        // Plain LAS / LAZ cannot refine: spread the whole budget over the file.
        let spans = self.chunk_table()?;
        let chosen = select_strided_chunks(&spans, budget);
        let origin = self.header().bbox_min;
        par_map(&chosen, |&idx| {
            let span = spans.get(idx).ok_or("Chunk index out of range")?;
            let node = NodeRef {
                offset: span.offset,
                byte_size: span.byte_size,
                point_count: usize::try_from(span.point_count).map_err(|e| e.to_string())?,
                origin,
            };
            let id = u64::try_from(idx).map_err(|e| e.to_string())?;
            self.build_batch(&node, (id, span.first_point), fields)
        })
    }

    fn reload_color(
        &self,
        batches: &[BatchRef],
        color_var: &str,
    ) -> Result<Vec<BatchColorUpdate>, BlockStoreError> {
        self.reload(batches, color_var)
    }

    fn reload_size(
        &self,
        batches: &[BatchRef],
        size_var: &str,
    ) -> Result<Vec<BatchColumnUpdate>, BlockStoreError> {
        let updates = self.reload(batches, size_var)?;
        Ok(updates.into_iter().map(|(id, col, _)| (id, col)).collect())
    }

    fn refine_for_view(
        &self,
        loaded_ids: &BTreeSet<u64>,
        view: &PointViewQuery,
        budget: usize,
        fields: &Fields,
    ) -> Result<PointRefinement, BlockStoreError> {
        self.refine(loaded_ids, view, budget, fields)
    }

    fn set_cache_limit(&self, bytes: usize) {
        self.record_cache().set_limit(bytes);
    }

    fn cached_bytes(&self) -> usize {
        self.record_bytes()
    }

    fn inspect_point(
        &self,
        batch: &BatchRef,
        local_idx: usize,
    ) -> Result<PointHoverDetails, BlockStoreError> {
        Ok(self.point_details(batch, local_idx)?)
    }
}

/// The colour field and the optional size field batches load with.
#[derive(Clone, Copy)]
pub(super) struct FieldPair {
    pub color: LasField,
    pub size: Option<LasField>,
}

/// `f` over `items`, in parallel on the desktop (the browser's worker has one thread).
pub(super) fn par_map<T: Sync, R: Send>(
    items: &[T],
    f: impl Fn(&T) -> Result<R, String> + Sync + Send,
) -> Result<Vec<R>, BlockStoreError> {
    #[cfg(not(target_arch = "wasm32"))]
    let out: Result<Vec<R>, String> = items.par_iter().map(f).collect();
    #[cfg(target_arch = "wasm32")]
    let out: Result<Vec<R>, String> = items.iter().map(f).collect();
    Ok(out?)
}

impl LasBlockStore {
    /// The field named `name`.
    fn field(&self, name: &str) -> Result<LasField, String> {
        let header = self.header();
        LasField::resolve(name, header.point_format, &header.extra_dims)
            .ok_or_else(|| format!("Unknown LAS variable '{name}'"))
    }

    pub(super) fn resolve_fields(
        &self,
        color: &str,
        size: Option<&str>,
    ) -> Result<FieldPair, String> {
        Ok(FieldPair {
            color: self.field(color)?,
            size: size.map(|s| self.field(s)).transpose()?,
        })
    }

    /// Field `var` of every batch it can locate (from the cache, or decoded now).
    fn reload(
        &self,
        batches: &[BatchRef],
        var: &str,
    ) -> Result<Vec<BatchColorUpdate>, BlockStoreError> {
        let field = self.field(var)?;
        let gps_origin = self.gps_origin_for(&[field]);
        let located: Vec<(u64, NodeRef)> = (batches.iter())
            .filter_map(|b| node_of(b).map(|n| (b.id, n)))
            .collect();
        par_map(&located, |(id, node)| {
            let (_, cols) = self.node_data(node, false, &[field], gps_origin)?;
            let (col, origin): Column = cols.into_iter().next().ok_or("No column decoded")?;
            Ok((*id, col, origin))
        })
    }

    pub(super) fn decode_copc_entries(
        &self,
        info: &CopcInfo,
        entries: &[HierarchyEntry],
        fields: FieldPair,
    ) -> Result<Vec<PointBatch>, BlockStoreError> {
        let packed: Vec<(u64, &HierarchyEntry)> = (entries.iter())
            .filter_map(|e| e.key.packed().map(|id| (id, e)))
            .collect();
        par_map(&packed, |&(id, entry)| {
            let node = NodeRef {
                offset: entry.offset,
                byte_size: u64::try_from(entry.byte_size).map_err(|e| e.to_string())?,
                point_count: entry.point_count_usize(),
                origin: entry.key.bounds(info).0,
            };
            self.build_batch(&node, (id, 0), fields)
        })
    }

    /// Batch `id` of `node` (whose first point is the file's `first_point`): positions, the
    /// colour column and the size column, each from the record cache or decoded now.
    fn build_batch(
        &self,
        node: &NodeRef,
        (id, first_point): (u64, u64),
        fields: FieldPair,
    ) -> Result<PointBatch, String> {
        let wanted: Vec<LasField> = std::iter::once(fields.color).chain(fields.size).collect();
        let gps_origin = self.gps_origin_for(&wanted);
        let (positions, mut cols) = self.node_data(node, true, &wanted, gps_origin)?;
        let (positions, bounds) = positions.ok_or("No positions decoded")?;
        let size = fields.size.and_then(|_| cols.pop()).map(|(s, _)| s);
        let (color, value_origin) = cols.pop().ok_or("No colour column decoded")?;
        Ok(PointBatch {
            id,
            origin: node.origin,
            positions,
            color,
            size,
            bounds,
            value_origin,
            locator: Some(PointBatchLocator {
                offset: node.offset,
                byte_size: node.byte_size,
                point_count: node.point_count,
                first_point,
            }),
        })
    }
}

/// The chunk a loaded batch came from (its positions are from the batch's origin).
pub(super) fn node_of(batch: &BatchRef) -> Option<NodeRef> {
    batch.locator.map(|loc| NodeRef {
        offset: loc.offset,
        byte_size: loc.byte_size,
        point_count: loc.point_count,
        origin: batch.origin,
    })
}
