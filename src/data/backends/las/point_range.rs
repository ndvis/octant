//! A range of points of one attribute in file order, as a 1D block: how the generic block
//! loading reads a LAS file (the plot reads batches instead, `batches.rs`).

use std::collections::HashMap;
use std::sync::Arc;

use crate::data::blocks::BlockStoreError;
use crate::data::octant_block::OctantBlock;
use crate::data::slice_request::{DimensionSelection, SliceRequest};

use super::attributes::LasField;
use super::records::NodeRef;
use super::store::LasBlockStore;

impl LasBlockStore {
    /// The points `request` selects of one attribute, as a 1D block (`BlockStore::fetch_block`).
    pub(super) fn fetch_points(
        &self,
        request: &SliceRequest,
    ) -> Result<OctantBlock, BlockStoreError> {
        let Some(field) = LasField::resolve(
            &request.variable,
            self.header().point_format,
            &self.header().extra_dims,
        ) else {
            return Err(format!("Unknown LAS variable '{}'", request.variable).into());
        };
        let (start, end) = match request.selections.first() {
            Some(DimensionSelection::Range { start, end }) => (*start, *end),
            Some(DimensionSelection::Index(i)) => (*i, i.saturating_add(1)),
            None => (0, 0),
        };
        let total = usize::try_from(self.header().point_count).unwrap_or(usize::MAX);
        let range = start.min(total)..end.min(total);
        let values = if range.is_empty() {
            Vec::new()
        } else {
            self.read_points(field, range.clone())
                .map_err(|e| -> BlockStoreError { e.into() })?
        };
        OctantBlock::new(
            request.variable.clone(),
            vec![values.len()],
            vec!["point".into()],
            vec![range.start],
            Arc::<[f32]>::from(values),
            HashMap::new(),
            HashMap::new(),
        )
    }

    /// `field` of the points `range` (in file order), through the chunks holding them.
    fn read_points(
        &self,
        field: LasField,
        range: std::ops::Range<usize>,
    ) -> Result<Vec<f32>, String> {
        let spans = self.chunk_table()?;
        let gps_origin = self.gps_origin_for(&[field]);
        let mut out = Vec::with_capacity(range.len());
        for span in spans.iter() {
            let s0 = usize::try_from(span.first_point).unwrap_or(usize::MAX);
            let count = usize::try_from(span.point_count).unwrap_or(0);
            let s1 = s0.saturating_add(count);
            if s1 <= range.start || s0 >= range.end {
                continue;
            }
            let node = NodeRef {
                offset: span.offset,
                byte_size: span.byte_size,
                point_count: count,
                origin: self.header().bbox_min,
            };
            let (_, cols) = self.node_data(&node, false, &[field], gps_origin)?;
            let (col, _) = cols.into_iter().next().ok_or("No column decoded")?;
            let lo = range.start.saturating_sub(s0);
            let hi = range.end.min(s1).saturating_sub(s0);
            out.extend_from_slice(col.get(lo..hi).unwrap_or(&[]));
        }
        Ok(out)
    }
}
