//! LAS / LAZ / COPC VLR and EVLR reading: the laszip, COPC info, Extra Bytes and CRS records.

use std::io::Cursor;

use hdf5_pure::FormatError;

use crate::data::backends::netcdf::pure::read_ahead::RangeSource;

use super::bytes::{trim_nul, u16_at, u64_at};
use super::copc::CopcInfo;
use super::crs::LasCrs;
use super::extra_bytes::{ExtraDimSpec, parse_extra_bytes_vlr};

/// Most VLRs (or EVLRs) a file may list: a count past this is a corrupt or hostile header.
pub const MAX_VLRS: u32 = 65_536;

/// laszip's compressor type for one unchunked stream of points, which this reader cannot seek.
const LAZ_POINTWISE: u16 = 1;

/// What the VLRs and EVLRs say about the points.
pub struct VlrInfo {
    pub laz_vlr: Option<laz::LazVlr>,
    pub copc_info: Option<CopcInfo>,
    pub extra_dims: Vec<ExtraDimSpec>,
    pub crs: LasCrs,
}

/// Every VLR after the header and every EVLR from `evlr_start` (when listed).
pub fn read_all_vlrs(
    source: &dyn RangeSource,
    raw: &las::raw::Header,
    evlr_start: Option<u64>,
) -> Result<VlrInfo, String> {
    let start = u64::from(raw.header_size);
    let end = u64::from(raw.offset_to_point_data);
    let count = raw.number_of_variable_length_records;
    let mut vlrs = read_vlrs(source, (start, end), count, false)?;
    if let (Some(at), Some(evlr)) = (evlr_start, &raw.evlr) {
        let range = (at, source.len());
        vlrs.extend(read_vlrs(source, range, evlr.number_of_evlrs, true)?);
    }
    let mut info = VlrInfo {
        laz_vlr: None,
        copc_info: None,
        extra_dims: Vec::new(),
        crs: LasCrs::default(),
    };
    let mut seen_extra_bytes = false;
    let mut crs_vlrs: Vec<(&str, u16, &[u8])> = Vec::new();
    for vlr in &vlrs {
        let user_id = trim_nul(&vlr.user_id);
        if user_id.eq_ignore_ascii_case("laszip encoded") && vlr.record_id == 22204 {
            info.laz_vlr = Some(parse_laszip(&vlr.data)?);
        } else if user_id.eq_ignore_ascii_case("copc") && vlr.record_id == 1 {
            info.copc_info = Some(CopcInfo::parse(&vlr.data)?);
        } else if user_id.eq_ignore_ascii_case("LASF_Spec") && vlr.record_id == 4 {
            // Each Extra Bytes record describes the extra bytes from offset 0: only the first.
            if !seen_extra_bytes {
                info.extra_dims = parse_extra_bytes_vlr(&vlr.data);
                seen_extra_bytes = true;
            }
        } else if user_id.eq_ignore_ascii_case("LASF_Projection") {
            crs_vlrs.push((user_id, vlr.record_id, &vlr.data));
        }
    }
    info.crs = LasCrs::from_vlrs(crs_vlrs.into_iter());
    Ok(info)
}

/// The laszip VLR, refused when its points are one unchunked stream.
fn parse_laszip(data: &[u8]) -> Result<laz::LazVlr, String> {
    if data.len() >= 2 && u16_at(data, 0) == LAZ_POINTWISE {
        return Err("Unsupported LAZ file: points are not compressed in chunks".into());
    }
    laz::LazVlr::read_from(&mut Cursor::new(data)).map_err(|e| format!("Invalid laszip VLR: {e}"))
}

/// Up to `count` (E)VLRs in `start..limit`; skips the COPC hierarchy EVLR (read on demand)
/// and records over 16 MiB.
pub fn read_vlrs(
    source: &dyn RangeSource,
    (start, limit): (u64, u64),
    count: u32,
    is_extended: bool,
) -> Result<Vec<las::raw::Vlr>, String> {
    if count > MAX_VLRS {
        return Err(format!("LAS file lists {count} VLRs, more than {MAX_VLRS}"));
    }
    if count == 0 || start >= limit {
        return Ok(Vec::new());
    }
    let header_bytes = if is_extended { 60u64 } else { 54u64 };
    let mut pos = start;
    let mut vlrs = Vec::with_capacity(usize::try_from(count).unwrap_or(0).min(256));
    let mut hdr_buf = [0u8; 60];
    let hdr_buf = &mut hdr_buf[..if is_extended { 60 } else { 54 }];

    for _ in 0..count {
        if pos.saturating_add(header_bytes) > limit {
            break;
        }
        source
            .read_at(pos, hdr_buf)
            .map_err(|e: FormatError| format!("Failed to read LAS VLR header: {e}"))?;
        let data_len = if is_extended {
            u64_at(hdr_buf, 20)
        } else {
            u64::from(u16_at(hdr_buf, 20))
        };
        let total = header_bytes.saturating_add(data_len);
        if pos.saturating_add(total) > limit {
            break;
        }
        let is_copc_hier = is_extended
            && trim_nul(hdr_buf.get(2..18).unwrap_or(&[])).eq_ignore_ascii_case("copc")
            && u16_at(hdr_buf, 18) == 1000;
        if !is_copc_hier
            && data_len <= 16 * 1024 * 1024
            && let Ok(total_usize) = usize::try_from(total)
        {
            let mut full = vec![0u8; total_usize];
            source
                .read_at(pos, &mut full)
                .map_err(|e: FormatError| format!("Failed to read LAS VLR body: {e}"))?;
            if let Ok(vlr) = las::raw::Vlr::read_from(&mut Cursor::new(&full), is_extended) {
                vlrs.push(vlr);
            }
        }
        pos = pos.saturating_add(total);
    }
    Ok(vlrs)
}
