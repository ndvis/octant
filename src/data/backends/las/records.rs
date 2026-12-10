//! What the LAS store keeps of each chunk (COPC node or LAZ chunk) between uses, decoded on
//! demand: its bytes as stored (read from the file once), its positions, one column per field
//! asked for (decompressing only that field's layers), and all fields only for hover.

use std::sync::Arc;

use super::attributes::LasField;
use super::attributes::selection_for_fields;
use super::columns::{Bounds, decode_field_only, decode_positions};
use super::decompress::{decompress_records, read_chunk_bytes};
use super::record_cache::{Key, Value};
use super::store::LasBlockStore;

/// One chunk of the file: where it is, how many points, and the origin its positions are from.
#[derive(Debug, Clone, Copy)]
pub struct NodeRef {
    pub offset: u64,
    pub byte_size: u64,
    pub point_count: usize,
    pub origin: [f64; 3],
}

/// One decoded column and the `f64` origin subtracted from it (GPS time), if any.
pub type Column = (Arc<[f32]>, Option<f64>);

/// A chunk's positions (offsets from its origin) and their bounds.
pub type Positions = (Arc<[f32]>, Bounds);

impl LasBlockStore {
    /// The chunk's stored bytes, read from the file only the first time.
    fn stored(&self, node: &NodeRef) -> Result<Arc<[u8]>, String> {
        let key = Key::Stored(node.offset);
        if let Some(Value::Bytes(b)) = self.record_cache().get(key) {
            return Ok(b);
        }
        let bytes: Arc<[u8]> = Arc::from(read_chunk_bytes(
            self.source().as_ref(),
            self.header(),
            node,
        )?);
        self.record_cache().insert(key, Value::Bytes(bytes.clone()));
        Ok(bytes)
    }

    /// The chunk's positions (with `want_positions`) and a column per field of `fields`, each
    /// from the cache or decoded now in one pass over only the layers still missing.
    pub fn node_data(
        &self,
        node: &NodeRef,
        want_positions: bool,
        fields: &[LasField],
        gps_origin: Option<f64>,
    ) -> Result<(Option<Positions>, Vec<Column>), String> {
        let off = node.offset;
        let (mut positions, mut columns) = self.cached(off, fields);
        let need_positions = want_positions && positions.is_none();
        let missing: Vec<LasField> = fields
            .iter()
            .zip(&columns)
            .filter(|(_, c)| c.is_none())
            .map(|(f, _)| *f)
            .collect();
        if need_positions || !missing.is_empty() {
            let stored = self.stored(node)?;
            let sel = selection_for_fields(&missing);
            let color = self.color_scale_for(&missing);
            let raw = decompress_records(self.header(), &stored, node.point_count, sel)?;
            if need_positions {
                let (p, b) = decode_positions(&raw, self.header(), node.origin)?;
                self.record_cache()
                    .insert(Key::Positions(off), Value::Positions(p.clone(), b));
                positions = Some((p, b));
            }
            for (field, slot) in fields.iter().zip(columns.iter_mut()) {
                if slot.is_none() {
                    let col = decode_field_only(&raw, self.header(), field, gps_origin, color)?;
                    self.record_cache()
                        .insert(Key::Column(off, *field), Value::Column(col.clone()));
                    *slot = Some(col);
                }
            }
        }
        let columns = columns.into_iter().flatten().collect();
        Ok((positions.filter(|_| want_positions), columns))
    }

    /// The chunk at `off`'s cached positions and, per field of `fields`, its cached column.
    fn cached(&self, off: u64, fields: &[LasField]) -> (Option<Positions>, Vec<Option<Column>>) {
        let mut cache = self.record_cache();
        let positions = match cache.get(Key::Positions(off)) {
            Some(Value::Positions(p, b)) => Some((p, b)),
            _ => None,
        };
        let columns: Vec<Option<Column>> = fields
            .iter()
            .map(|f| match cache.get(Key::Column(off, *f)) {
                Some(Value::Column(c)) => Some(c),
                _ => None,
            })
            .collect();
        (positions, columns)
    }

    /// The colour scale decoding `fields` needs: sampled only when one of them is a colour.
    fn color_scale_for(&self, fields: &[LasField]) -> super::color::ColorScale {
        if fields.iter().any(super::color::is_direct_color_field) {
            self.color_scale()
        } else {
            super::color::ColorScale::default()
        }
    }

    /// Every field of the chunk's records (for hover and attribute sampling).
    pub fn full_records(&self, node: &NodeRef) -> Result<Arc<[u8]>, String> {
        let key = Key::Records(node.offset);
        if let Some(Value::Bytes(b)) = self.record_cache().get(key) {
            return Ok(b);
        }
        let stored = self.stored(node)?;
        let all = laz::DecompressionSelection::all();
        let raw: Arc<[u8]> = Arc::from(decompress_records(
            self.header(),
            &stored,
            node.point_count,
            all,
        )?);
        self.record_cache().insert(key, Value::Bytes(raw.clone()));
        Ok(raw)
    }

    /// The raw record of point `local_idx` of `node`, every field decoded.
    pub fn hover_record(&self, node: &NodeRef, local_idx: usize) -> Result<Vec<u8>, String> {
        let records = self.full_records(node)?;
        let rec_len = usize::from(self.header().point_record_length);
        let start = local_idx
            .checked_mul(rec_len)
            .ok_or_else(|| "Point record offset overflow".to_string())?;
        let end = start
            .checked_add(rec_len)
            .ok_or_else(|| "Point record end overflow".to_string())?;
        let rec = records
            .get(start..end)
            .ok_or_else(|| "Point index out of chunk bounds".to_string())?;
        Ok(rec.to_vec())
    }
}
