//! LAZ chunk table reading, chunk selection, selective decompression, and uncompressed LAS reads.

use std::io::Cursor;

use hdf5_pure::FormatError;

use crate::data::backends::netcdf::pure::read_ahead::RangeSource;

use super::header::LasHeaderInfo;

/// Largest chunk table read (its entries are compressed, a few bytes each).
const MAX_CHUNK_TABLE_BYTES: u64 = 64 * 1024 * 1024;

/// One compressed LAZ chunk (or uncompressed LAS slice) in the file.
#[derive(Debug, Clone, Copy)]
pub struct ChunkSpan {
    /// Byte offset of this chunk's payload in the file.
    pub offset: u64,
    /// Compressed byte size (or raw byte size for uncompressed `.las`).
    pub byte_size: u64,
    /// Number of point records in this chunk.
    pub point_count: u64,
    /// Index of the first point of this chunk in the file (for plain LAS/LAZ).
    pub first_point: u64,
}

/// Reads the LAZ chunk table from `source` (plain LAZ, non-COPC).
pub fn read_laz_chunk_table(
    source: &dyn RangeSource,
    header: &LasHeaderInfo,
) -> Result<Vec<ChunkSpan>, String> {
    let Some(laz_vlr) = &header.laz_vlr else {
        return Ok(build_uncompressed_chunks(header));
    };
    let mut off_buf = [0u8; 8];
    source
        .read_at(header.offset_to_point_data, &mut off_buf)
        .map_err(|e: FormatError| format!("Failed to read LAZ chunk table offset: {e}"))?;
    let table_offset = chunk_table_offset(source, header, i64::from_le_bytes(off_buf))?;
    let table_bytes = read_table_bytes(source, header, table_offset)?;

    let table = laz::laszip::ChunkTable::read_from(&mut Cursor::new(&table_bytes), laz_vlr)
        .map_err(|e| format!("Failed to parse LAZ chunk table: {e}"))?;

    let mut spans = Vec::with_capacity(table.len());
    let mut cur_offset = header.offset_to_point_data.saturating_add(8);
    let mut first_point = 0u64;
    for entry in table.as_ref() {
        let count = entry
            .point_count
            .min(header.point_count.saturating_sub(first_point));
        // Chunks past the header's point count hold nothing to read.
        // shortcut: a chunk cut to a small part of its points may fail `read_chunk_bytes`'s
        // size cap; carry the entry's own count into the cap if such files show up.
        if count == 0 {
            break;
        }
        spans.push(ChunkSpan {
            offset: cur_offset,
            byte_size: entry.byte_count,
            point_count: count,
            first_point,
        });
        cur_offset = cur_offset.saturating_add(entry.byte_count);
        first_point = first_point.saturating_add(count);
    }
    Ok(spans)
}

/// The chunk table's bytes behind the 8-byte offset `ChunkTable::read_from` expects first:
/// its 8-byte header and about 16 bytes per chunk it lists, never into the EVLRs.
pub(super) fn read_table_bytes(
    source: &dyn RangeSource,
    header: &LasHeaderInfo,
    table_offset: u64,
) -> Result<Vec<u8>, String> {
    let mut head = [0u8; 8];
    source
        .read_at(table_offset, &mut head)
        .map_err(|e: FormatError| format!("Failed to read LAZ chunk table: {e}"))?;
    let chunks = u64::from(u32::from_le_bytes([head[4], head[5], head[6], head[7]]));
    let end = (header.evlr_start)
        .filter(|&at| at > table_offset)
        .unwrap_or(header.file_size);
    let len = chunks
        .saturating_mul(16)
        .saturating_add(8 + 1024)
        .min(end.saturating_sub(table_offset))
        .min(MAX_CHUNK_TABLE_BYTES);
    let len = usize::try_from(len).map_err(|_| "LAZ chunk table size overflow".to_string())?;
    let mut bytes = vec![0u8; 8usize.saturating_add(len)];
    let (offset, table) = bytes.split_at_mut(8);
    offset.copy_from_slice(&8i64.to_le_bytes());
    source
        .read_direct(table_offset, table)
        .map_err(|e: FormatError| format!("Failed to read LAZ chunk table: {e}"))?;
    Ok(bytes)
}

/// Where the chunk table starts: `stored`, or for a file written as a stream (`-1`), the
/// offset in its last 8 bytes (as laz reads it).
fn chunk_table_offset(
    source: &dyn RangeSource,
    header: &LasHeaderInfo,
    stored: i64,
) -> Result<u64, String> {
    let offset = if stored == -1 {
        let mut tail = [0u8; 8];
        let at = header
            .file_size
            .checked_sub(8)
            .ok_or("LAZ file too short")?;
        source
            .read_at(at, &mut tail)
            .map_err(|e: FormatError| format!("Failed to read LAZ chunk table offset: {e}"))?;
        i64::from_le_bytes(tail)
    } else {
        stored
    };
    u64::try_from(offset)
        .ok()
        .filter(|&o| o > header.offset_to_point_data && o < header.file_size)
        .ok_or_else(|| "LAZ file has no chunk table".to_owned())
}

/// Splits an uncompressed `.las` file into fixed-size chunk spans (~50 000 points each).
pub fn build_uncompressed_chunks(header: &LasHeaderInfo) -> Vec<ChunkSpan> {
    const CHUNK_POINTS: u64 = 50_000;
    let rec_len = u64::from(header.point_record_length);
    if rec_len == 0 || header.point_count == 0 {
        return Vec::new();
    }
    // A header may claim more points than the file holds (truncated or hostile): only those.
    let held = header.file_size.saturating_sub(header.offset_to_point_data) / rec_len;
    let points = header.point_count.min(held);
    let num_chunks = points.div_ceil(CHUNK_POINTS);
    let mut spans = Vec::with_capacity(usize::try_from(num_chunks).unwrap_or(0));
    let mut first = 0u64;
    while first < points {
        let count = CHUNK_POINTS.min(points - first);
        spans.push(ChunkSpan {
            offset: header
                .offset_to_point_data
                .saturating_add(first.saturating_mul(rec_len)),
            byte_size: count.saturating_mul(rec_len),
            point_count: count,
            first_point: first,
        });
        first = first.saturating_add(count);
    }
    spans
}

/// Selects chunk indices spread evenly across `spans` up to `point_budget` (every k-th chunk first).
pub fn select_strided_chunks(spans: &[ChunkSpan], point_budget: usize) -> Vec<usize> {
    if spans.is_empty() || point_budget == 0 {
        return Vec::new();
    }
    let total_points: usize = spans
        .iter()
        .map(|s| usize::try_from(s.point_count).unwrap_or(usize::MAX))
        .fold(0usize, usize::saturating_add);
    if total_points <= point_budget {
        return (0..spans.len()).collect();
    }
    let stride = (total_points / point_budget).max(1);
    let mut chosen = Vec::new();
    let mut acc = 0usize;
    let mut idx = 0usize;
    while idx < spans.len() {
        let pts = usize::try_from(spans[idx].point_count).unwrap_or(0);
        if acc > 0 && acc.saturating_add(pts) > point_budget {
            break;
        }
        chosen.push(idx);
        acc = acc.saturating_add(pts);
        idx = idx.saturating_add(stride);
    }
    chosen
}
