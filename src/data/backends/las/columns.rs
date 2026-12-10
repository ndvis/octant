//! Decodes a chunk's raw point records into per-batch columns: positions, or one attribute,
//! reading only that field of each record (`layout.rs`).

use std::sync::Arc;

use super::attributes::{ADJUSTED_GPS_OFFSET, GpsTimeKind, LasField};
use super::header::LasHeaderInfo;
use super::records::Column;

/// World-space `[min, max]` of a chunk's points.
pub type Bounds = ([f64; 3], [f64; 3]);

/// The records of `raw`, each `point_record_length` bytes.
pub fn records<'a>(
    raw: &'a [u8],
    header: &LasHeaderInfo,
) -> Result<std::slice::ChunksExact<'a, u8>, String> {
    match usize::from(header.point_record_length) {
        0 => Err("LAS point record length is 0".into()),
        len => Ok(raw.chunks_exact(len)),
    }
}

/// Interleaved XYZ offsets from `origin` of raw point records, and their bounds.
pub fn decode_positions(
    raw: &[u8],
    header: &LasHeaderInfo,
    origin: [f64; 3],
) -> Result<(Arc<[f32]>, Bounds), String> {
    let recs = records(raw, header)?;
    let mut positions = Vec::with_capacity(recs.len().saturating_mul(3));
    let mut min_b = [f64::INFINITY; 3];
    let mut max_b = [f64::NEG_INFINITY; 3];
    for rec in recs {
        let p = header.world_xyz(header.layout.xyz(rec));
        for i in 0..3 {
            min_b[i] = min_b[i].min(p[i]);
            max_b[i] = max_b[i].max(p[i]);
            positions.push((p[i] - origin[i]) as f32);
        }
    }
    if positions.is_empty() {
        (min_b, max_b) = (origin, origin);
    }
    Ok((Arc::from(positions), (min_b, max_b)))
}

/// One attribute `field` of raw point records, and the `f64` origin taken off its values
/// (GPS time: `gps_origin`, else the first point's time); colours scale by `color`.
pub fn decode_field_only(
    raw: &[u8],
    header: &LasHeaderInfo,
    field: &LasField,
    gps_origin: Option<f64>,
    color: super::color::ColorScale,
) -> Result<Column, String> {
    let recs = records(raw, header)?;
    if super::color::is_direct_color_field(field) {
        let packed = super::color::pack_direct_color(recs, header, field, color);
        return Ok((packed, None));
    }
    if matches!(field, LasField::GpsTime) {
        return Ok(gps_column(recs, header, gps_origin));
    }
    let values: Vec<f32> = recs.map(|rec| field_value(header, rec, *field)).collect();
    Ok((Arc::from(values), None))
}

/// GPS times less their origin (`NaN` where a format has none).
fn gps_column(
    recs: std::slice::ChunksExact<'_, u8>,
    header: &LasHeaderInfo,
    gps_origin: Option<f64>,
) -> Column {
    let layout = &header.layout;
    let time =
        |rec: &[u8]| (layout.gps_time(rec)).map(|t| normalize_gps_time(t, header.gps_time_kind));
    let origin = gps_origin.or_else(|| recs.clone().next().and_then(time));
    let values: Vec<f32> = recs
        .map(|rec| time(rec).map_or(f32::NAN, |t| (t - origin.unwrap_or(0.0)) as f32))
        .collect();
    (Arc::from(values), origin)
}

/// The value of `field` (not GPS time or a direct colour) in one record.
fn field_value(header: &LasHeaderInfo, rec: &[u8], field: LasField) -> f32 {
    let l = &header.layout;
    let flag = |b: bool| f32::from(u8::from(b));
    match field {
        LasField::X | LasField::Y | LasField::Z => {
            let p = header.world_xyz(l.xyz(rec));
            match field {
                LasField::X => (p[0] - header.bbox_min[0]) as f32,
                LasField::Y => (p[1] - header.bbox_min[1]) as f32,
                _ => p[2] as f32,
            }
        }
        LasField::Intensity => f32::from(l.intensity(rec)),
        LasField::ReturnNumber => f32::from(l.flags(rec).return_number),
        LasField::NumberOfReturns => f32::from(l.flags(rec).number_of_returns),
        LasField::ScanDirectionFlag => flag(l.flags(rec).scan_direction),
        LasField::EdgeOfFlightLine => flag(l.flags(rec).edge_of_flight_line),
        LasField::Classification => f32::from(l.flags(rec).classification),
        LasField::Synthetic => flag(l.flags(rec).synthetic),
        LasField::KeyPoint => flag(l.flags(rec).key_point),
        LasField::Withheld => flag(l.flags(rec).withheld),
        LasField::Overlap => flag(l.flags(rec).overlap),
        LasField::ScannerChannel => f32::from(l.flags(rec).scanner_channel),
        LasField::ScanAngleRank | LasField::ScanAngle => l.scan_angle_deg(rec),
        LasField::UserData => f32::from(l.user_data(rec)),
        LasField::PointSourceId => f32::from(l.point_source_id(rec)),
        LasField::Infrared => l.nir(rec).map_or(f32::NAN, f32::from),
        LasField::Extra(idx) => {
            (header.extra_dims.get(idx)).map_or(f32::NAN, |dim| dim.decode_f32(l.extra_bytes(rec)))
        }
        // Decoded by `gps_column` and `color::pack_direct_color`.
        LasField::GpsTime
        | LasField::Rgb
        | LasField::RgbaIntensity
        | LasField::Red
        | LasField::Green
        | LasField::Blue => f32::NAN,
    }
}

pub fn normalize_gps_time(raw: f64, kind: GpsTimeKind) -> f64 {
    match kind {
        GpsTimeKind::AdjustedStandard => raw + ADJUSTED_GPS_OFFSET,
        GpsTimeKind::WeekSeconds => raw,
    }
}

impl super::store::LasBlockStore {
    /// GPS time's origin for decoding `fields`: `None` unless they hold GPS time (finding it
    /// may read a chunk).
    pub(super) fn gps_origin_for(&self, fields: &[LasField]) -> Option<f64> {
        fields
            .contains(&LasField::GpsTime)
            .then(|| self.gps_origin())
            .flatten()
    }

    /// GPS time's origin, so every batch's times share it: the COPC file's earliest time,
    /// else the first point's (read once).
    fn gps_origin(&self) -> Option<f64> {
        *self.gps_origin_cell().get_or_init(|| {
            let header = self.header();
            let copc = (header.copc_info.as_ref())
                .and_then(|c| copc_gps_minimum(c.gpstime_minimum, c.gpstime_maximum));
            let time = match copc {
                Some(t) => t,
                None => self.first_gps_time()?,
            };
            Some(normalize_gps_time(time, header.gps_time_kind))
        })
    }

    /// The file's first point's stored GPS time, when its format has one.
    fn first_gps_time(&self) -> Option<f64> {
        let header = self.header();
        if !super::attributes::has_gps_time(header.point_format) {
            return None;
        }
        let span = *self.chunk_table().ok()?.first()?;
        let node = super::records::NodeRef {
            offset: span.offset,
            byte_size: span.byte_size,
            point_count: usize::try_from(span.point_count).ok()?,
            origin: header.bbox_min,
        };
        let time = header.layout.gps_time(&self.hover_record(&node, 0).ok()?)?;
        time.is_finite().then_some(time)
    }
}

/// The COPC info's earliest GPS time, unless the writer left the range unset (zeros) or
/// filled it with nonsense.
fn copc_gps_minimum(min: f64, max: f64) -> Option<f64> {
    let set = min.is_finite() && max.is_finite() && min <= max && max > 0.0 && min != 0.0;
    set.then_some(min)
}

#[cfg(test)]
mod tests {
    use super::copc_gps_minimum;

    #[test]
    fn copc_gps_range_unset_or_invalid_is_missing() {
        assert_eq!(copc_gps_minimum(1.5e8, 1.6e8), Some(1.5e8));
        assert_eq!(copc_gps_minimum(-2.0, 3.0), Some(-2.0));
        assert_eq!(copc_gps_minimum(0.0, 0.0), None);
        assert_eq!(copc_gps_minimum(0.0, 5.0), None);
        assert_eq!(copc_gps_minimum(5.0, 4.0), None);
        assert_eq!(copc_gps_minimum(-5.0, -1.0), None);
        assert_eq!(copc_gps_minimum(f64::NAN, 4.0), None);
        assert_eq!(copc_gps_minimum(1.0, f64::INFINITY), None);
    }
}
