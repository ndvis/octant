//! LAS / LAZ / COPC header and VLR parsing into `LasHeaderInfo`.

use std::io::Cursor;

use hdf5_pure::FormatError;

use crate::data::backends::netcdf::pure::read_ahead::RangeSource;

use super::attributes::GpsTimeKind;
use super::bytes::{trim_nul, u16_at};
use super::copc::CopcInfo;
use super::crs::LasCrs;
use super::extra_bytes::ExtraDimSpec;
use super::layout::Layout;
use super::vlrs::read_all_vlrs;

/// Magic 4-byte signature of every LAS/LAZ/COPC file.
pub const LAS_SIGNATURE: &[u8; 4] = b"LASF";

/// Parsed metadata from a LAS / LAZ / COPC file header and VLRs (no points decoded).
#[derive(Debug, Clone)]
pub struct LasHeaderInfo {
    pub version_major: u8,
    pub version_minor: u8,
    pub global_encoding: u16,
    pub system_identifier: String,
    pub generating_software: String,
    pub creation_year: u16,
    pub creation_day: u16,
    pub point_format: u8,
    pub is_compressed: bool,
    pub point_record_length: u16,
    /// Where each field sits in a point record.
    pub layout: Layout,
    pub offset_to_point_data: u64,
    pub point_count: u64,
    pub file_size: u64,
    /// Where the EVLRs start, when the header lists any inside the file.
    pub evlr_start: Option<u64>,
    pub scales: [f64; 3],
    pub offsets: [f64; 3],
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub laz_vlr: Option<laz::LazVlr>,
    pub copc_info: Option<CopcInfo>,
    pub crs: LasCrs,
    pub extra_dims: Vec<ExtraDimSpec>,
    pub gps_time_kind: GpsTimeKind,
}

impl LasHeaderInfo {
    /// Parses the LAS header and VLRs from `source` (no points, no COPC hierarchy).
    pub fn read_from_source(source: &dyn RangeSource) -> Result<Self, String> {
        let file_size = source.len();
        let raw = read_raw_header(source, file_size)?;
        let point_format = raw.point_data_record_format & 0x3F;
        let is_compressed = (raw.point_data_record_format & 0xC0) != 0;
        let point_count = raw
            .large_file
            .as_ref()
            .map(|lf| lf.number_of_point_records)
            .filter(|&n| n > 0)
            .unwrap_or_else(|| u64::from(raw.number_of_point_records));
        let offset_to_point_data = u64::from(raw.offset_to_point_data);
        check_transform(&raw)?;
        let evlr_start = evlr_start(&raw, file_size);
        let vlrs = read_all_vlrs(source, &raw, evlr_start)?;
        if is_compressed && vlrs.laz_vlr.is_none() {
            return Err("Compressed LAZ file has no readable laszip VLR".into());
        }
        let gps_sample = vlrs.copc_info.as_ref().map(|c| c.gpstime_maximum);
        Ok(Self {
            version_major: raw.version.major,
            version_minor: raw.version.minor,
            global_encoding: raw.global_encoding,
            system_identifier: trim_nul(&raw.system_identifier).to_owned(),
            generating_software: trim_nul(&raw.generating_software).to_owned(),
            creation_year: raw.file_creation_year,
            creation_day: raw.file_creation_day_of_year,
            point_format,
            is_compressed: is_compressed || vlrs.laz_vlr.is_some(),
            point_record_length: raw.point_data_record_length,
            layout: Layout::of(point_format, raw.point_data_record_length)?,
            offset_to_point_data,
            point_count,
            file_size,
            evlr_start,
            scales: [raw.x_scale_factor, raw.y_scale_factor, raw.z_scale_factor],
            offsets: [raw.x_offset, raw.y_offset, raw.z_offset],
            bbox_min: [raw.min_x, raw.min_y, raw.min_z],
            bbox_max: [raw.max_x, raw.max_y, raw.max_z],
            laz_vlr: vlrs.laz_vlr,
            copc_info: vlrs.copc_info,
            crs: vlrs.crs,
            extra_dims: vlrs.extra_dims,
            gps_time_kind: GpsTimeKind::detect(raw.global_encoding, gps_sample),
        })
    }

    /// World coordinates of stored integer coordinates (`Layout::xyz`).
    pub fn world_xyz(&self, xyz: [i32; 3]) -> [f64; 3] {
        [0, 1, 2].map(|i| f64::from(xyz[i]) * self.scales[i] + self.offsets[i])
    }

    pub fn is_copc(&self) -> bool {
        self.copc_info.is_some()
    }
}

/// The fixed header, checked for the `LASF` signature.
fn read_raw_header(source: &dyn RangeSource, file_size: u64) -> Result<las::raw::Header, String> {
    if file_size < 227 {
        return Err(format!("LAS file too small ({file_size} bytes)"));
    }
    // The header may be longer than its version's (padding): read all `header_size` bytes.
    let mut size_buf = [0u8; 2];
    source
        .read_at(94, &mut size_buf)
        .map_err(|e: FormatError| format!("Failed to read LAS header: {e}"))?;
    let header_size = u64::from(u16_at(&size_buf, 0));
    let head_len = usize::try_from(header_size.max(375).min(file_size))
        .map_err(|_| "LAS header size overflow".to_string())?;
    let mut head_buf = vec![0u8; head_len];
    source
        .read_at(0, &mut head_buf)
        .map_err(|e: FormatError| format!("Failed to read LAS header: {e}"))?;
    if head_buf.get(0..4) != Some(LAS_SIGNATURE.as_slice()) {
        return Err("Not a LAS/LAZ file (missing 'LASF' signature)".into());
    }
    las::raw::Header::read_from(&mut Cursor::new(&head_buf))
        .map_err(|e| format!("Invalid LAS header: {e}"))
}

/// Where the EVLRs start, when the header lists any inside the file.
fn evlr_start(raw: &las::raw::Header, file_size: u64) -> Option<u64> {
    raw.evlr
        .as_ref()
        .filter(|e| e.number_of_evlrs > 0)
        .map(|e| e.start_of_first_evlr)
        .filter(|&at| at > 0 && at < file_size)
}

/// Refuses scales, offsets and bounds no point can be placed with (zero or non-finite).
fn check_transform(raw: &las::raw::Header) -> Result<(), String> {
    let scales = [raw.x_scale_factor, raw.y_scale_factor, raw.z_scale_factor];
    if scales.iter().any(|s| !s.is_finite() || *s == 0.0) {
        return Err(format!("Invalid LAS scale factors {scales:?}"));
    }
    let values = [
        raw.x_offset,
        raw.y_offset,
        raw.z_offset,
        raw.min_x,
        raw.min_y,
        raw.min_z,
        raw.max_x,
        raw.max_y,
        raw.max_z,
    ];
    if values.iter().any(|v| !v.is_finite()) {
        return Err("LAS header offsets or bounds are not finite".into());
    }
    Ok(())
}
