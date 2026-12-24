//! A combined variable's block (`metadata::rgb`): its parts, each read by the store's own
//! reader, stacked along the band dimension.

use super::store::BlockStoreError;
use crate::metadata::rgb::{RGB_DIM, rgb_parts};
use crate::octant_block::OctantBlock;
use crate::slice_request::SliceRequest;

/// What a request for a combined variable reads.
pub(super) struct RgbStack<'a> {
    name: &'a str,
    /// The first band read, and the variable of each band from it on.
    start: usize,
    bands: Vec<&'a str>,
    /// One request per variable, however many bands show it.
    pub requests: Vec<SliceRequest>,
}

impl<'a> RgbStack<'a> {
    /// The stack `slice` asks for; `None` when it reads one variable.
    pub fn of(slice: &'a SliceRequest) -> Result<Option<Self>, BlockStoreError> {
        let name = slice.variable.as_str();
        let Some(parts) = rgb_parts(name) else {
            return Ok(None);
        };
        let Some((band, rest)) = slice.selections.split_first() else {
            return Err(format!("'{name}' needs a selection of its bands").into());
        };
        let (start, end) = band.clamp(parts.len());
        let bands = parts[start..end].to_vec();
        let mut requests: Vec<SliceRequest> = Vec::new();
        for part in &bands {
            if !requests.iter().any(|r| r.variable == *part) {
                requests.push(SliceRequest::new(*part, rest.to_vec()));
            }
        }
        Ok(Some(Self {
            name,
            start,
            bands,
            requests,
        }))
    }

    /// The parts' `blocks`, one per request, as one block.
    pub fn build(&self, blocks: Vec<OctantBlock>) -> Result<OctantBlock, BlockStoreError> {
        let Some(first) = blocks.first() else {
            return Err(format!("'{}' has no bands to read", self.name).into());
        };
        let same_grid = |b: &OctantBlock| {
            b.shape == first.shape
                && b.origin == first.origin
                && b.dimension_names == first.dimension_names
                && b.flipped_dims == first.flipped_dims
                && same_coordinates(first, b)
        };
        if let Some(i) = blocks.iter().position(|b| !same_grid(b)) {
            let (a, b) = (&self.requests[0].variable, &self.requests[i].variable);
            return Err(format!("'{a}' and '{b}' are not on the same grid").into());
        }
        let len = first.values.len().checked_mul(self.bands.len());
        let mut values = Vec::with_capacity(len.ok_or("The combined block is too large")?);
        for band in &self.bands {
            let block = self.requests.iter().zip(&blocks);
            if let Some((_, block)) = block.into_iter().find(|(r, _)| r.variable == *band) {
                values.extend_from_slice(&block.values);
            }
        }
        let behind = |band, dims: &[usize]| [&[band], dims].concat();
        let mut names = first.dimension_names.clone();
        names.insert(0, RGB_DIM.to_string());
        let mut block = OctantBlock::new(
            self.name.to_string(),
            behind(self.bands.len(), &first.shape),
            names,
            behind(self.start, &first.origin),
            values,
            first.coordinates.clone(),
            first.attributes.clone(),
        )?;
        block.flipped_dims.clone_from(&first.flipped_dims);
        Ok(block)
    }
}

/// Whether the dimensions both blocks have coordinates of lie at the same ones
/// (missing coordinates, NaN, match).
fn same_coordinates(a: &OctantBlock, b: &OctantBlock) -> bool {
    a.coordinates.iter().all(|(dim, values)| {
        b.coordinates.get(dim).is_none_or(|o| {
            values.len() == o.len()
                && values
                    .iter()
                    .zip(o)
                    .all(|(x, y)| x == y || (x.is_nan() && y.is_nan()))
        })
    })
}
