//! A chunk's stored bytes (bounded before they are read) and its decoded point records.

use std::io::Cursor;

use hdf5_pure::FormatError;
use laz::DecompressionSelection;
use laz::record::{
    LayeredPointRecordDecompressor, RecordDecompressor, SequentialPointRecordDecompressor,
};

use crate::data::backends::netcdf::pure::read_ahead::RangeSource;

use super::header::LasHeaderInfo;
use super::records::NodeRef;

/// Most points one chunk may hold: a chunk claiming more is refused before its bytes are
/// read (LAZ writes 50 000 a chunk, COPC nodes hold far fewer than this).
pub const MAX_CHUNK_POINTS: usize = 1 << 22;

/// Slack over twice the raw records a compressed chunk may take (layer sizes, coder state).
const CHUNK_SLACK_BYTES: u64 = 64 * 1024;

/// Hard ceiling on one chunk's stored bytes, regardless of `point_record_length`.
pub const MAX_CHUNK_BYTES: u64 = 128 * 1024 * 1024;

/// The chunk's bytes as stored in the file (compressed for LAZ), refused before reading when
/// it claims more points, or more bytes than its points could take.
pub fn read_chunk_bytes(
    source: &dyn RangeSource,
    header: &LasHeaderInfo,
    node: &NodeRef,
) -> Result<Vec<u8>, String> {
    check_point_count(node.point_count)?;
    let raw_len = u64::try_from(node.point_count)
        .map_err(|e| e.to_string())?
        .saturating_mul(u64::from(header.point_record_length));
    let max_len = raw_len
        .saturating_mul(2)
        .saturating_add(CHUNK_SLACK_BYTES)
        .min(MAX_CHUNK_BYTES);
    if node.byte_size > max_len {
        return Err(format!(
            "LAS/LAZ chunk of {} points claims {} bytes, more than {max_len}",
            node.point_count, node.byte_size
        ));
    }
    let len = usize::try_from(node.byte_size)
        .ok()
        .filter(|_| {
            (node.offset)
                .checked_add(node.byte_size)
                .is_some_and(|end| end <= source.len())
        })
        .ok_or("LAS/LAZ chunk lies past the end of the file")?;
    let mut bytes = vec![0u8; len];
    source
        .read_direct(node.offset, &mut bytes)
        .map_err(|e: FormatError| format!("Failed to read LAS/LAZ chunk: {e}"))?;
    Ok(bytes)
}

fn check_point_count(point_count: usize) -> Result<(), String> {
    if point_count > MAX_CHUNK_POINTS {
        return Err(format!(
            "LAS/LAZ chunk claims {point_count} points, more than {MAX_CHUNK_POINTS}"
        ));
    }
    Ok(())
}

/// Point records of a chunk from its stored `bytes`, with the fields of `selection` filled
/// (layered LAZ decodes only those layers; point-wise LAZ and uncompressed files fill all).
pub fn decompress_records(
    header: &LasHeaderInfo,
    bytes: &[u8],
    point_count: usize,
    selection: DecompressionSelection,
) -> Result<Vec<u8>, String> {
    check_point_count(point_count)?;
    let rec_len = usize::from(header.point_record_length);
    let out_len = point_count
        .checked_mul(rec_len)
        .ok_or_else(|| "Chunk decoded byte size overflow".to_string())?;
    let Some(laz_vlr) = &header.laz_vlr else {
        return bytes
            .get(..out_len)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| "Uncompressed LAS chunk shorter than expected".into());
    };
    let mut decompressor = decompressor_for(laz_vlr, bytes, selection)?;
    let mut out = vec![0u8; out_len];
    for rec in out.chunks_exact_mut(rec_len) {
        decompressor
            .decompress_next(rec)
            .map_err(|e| format!("LAZ decompression failed: {e}"))?;
    }
    Ok(out)
}

/// The decompressor the laszip items' version calls for (as laz picks it: 1-2 point-wise,
/// 3-4 layered).
fn decompressor_for<'a>(
    laz_vlr: &laz::LazVlr,
    bytes: &'a [u8],
    selection: DecompressionSelection,
) -> Result<Box<dyn RecordDecompressor<Cursor<&'a [u8]>> + 'a>, String> {
    let version = laz_vlr.items().first().map(laz::LazItem::version);
    let mut d: Box<dyn RecordDecompressor<Cursor<&'a [u8]>> + 'a> = match version {
        Some(1 | 2) => Box::new(SequentialPointRecordDecompressor::new(Cursor::new(bytes))),
        Some(3 | 4) => {
            let mut d = LayeredPointRecordDecompressor::new(Cursor::new(bytes));
            d.set_selection(selection);
            Box::new(d)
        }
        _ => return Err(format!("Unsupported LAZ item version {version:?}")),
    };
    d.set_fields_from(laz_vlr.items())
        .map_err(|e| format!("LAZ decompressor init failed: {e}"))?;
    Ok(d)
}
