//! Every attribute of one hovered point, from its chunk's records (cached after the first
//! hover there), as attribute names and values for the hover card to word.

use crate::data::points_details::{DetailValue, PointHoverDetails, PointTime};
use crate::data::points_job::BatchRef;

use super::attributes::{ADJUSTED_GPS_OFFSET, GpsTimeKind};
use super::batches::node_of;
use super::classes::asprs_class_name;
use super::store::LasBlockStore;

impl LasBlockStore {
    pub(super) fn point_details(
        &self,
        batch: &BatchRef,
        local_idx: usize,
    ) -> Result<PointHoverDetails, String> {
        let (Some(loc), Some(node)) = (batch.locator, node_of(batch)) else {
            return Err("Batch has no source locator".into());
        };
        let rec = self.hover_record(&node, local_idx)?;
        let header = self.header();
        let l = &header.layout;
        let f = l.flags(&rec);
        let world_xyz = header.world_xyz(l.xyz(&rec));
        if !world_xyz.iter().all(|v| v.is_finite()) {
            return Err("The point's position is not a finite number".into());
        }
        let time =
            (l.gps_time(&rec).filter(|t| t.is_finite())).map(|t| match header.gps_time_kind {
                GpsTimeKind::AdjustedStandard => PointTime::Gps(t + ADJUSTED_GPS_OFFSET),
                GpsTimeKind::WeekSeconds => PointTime::WeekSeconds(t),
            });
        let flags = [
            ("Synthetic", f.synthetic),
            ("KeyPoint", f.key_point),
            ("Withheld", f.withheld),
            ("Overlap", f.overlap),
            ("EdgeOfFlightLine", f.edge_of_flight_line),
        ];
        // A COPC batch is one node, whose points are not numbered in the file's order.
        let index = (header.copc_info.is_none())
            .then(|| u64::try_from(local_idx).ok())
            .flatten()
            .map(|i| loc.first_point.saturating_add(i));
        Ok(PointHoverDetails {
            world_xyz,
            point_index: index,
            total_points: header.point_count,
            classification: Some((
                f.classification,
                asprs_class_name(header.point_format, f.classification).map(str::to_owned),
            )),
            returns: Some((f.return_number, f.number_of_returns)),
            time,
            rows: self.detail_rows(&rec),
            flags: (flags.iter())
                .filter(|(_, set)| *set)
                .map(|(name, _)| (*name).to_owned())
                .collect(),
        })
    }

    /// The point's other attributes, by their names in the Color list.
    fn detail_rows(&self, rec: &[u8]) -> Vec<(String, DetailValue)> {
        let header = self.header();
        let l = &header.layout;
        let f = l.flags(rec);
        let int = |v: u16| DetailValue::Int(i64::from(v));
        let mut rows = vec![("Intensity".to_owned(), int(l.intensity(rec)))];
        let angle = if header.point_format >= 6 {
            "ScanAngle"
        } else {
            "ScanAngleRank"
        };
        rows.push((
            angle.to_owned(),
            DetailValue::Degrees(l.scan_angle_deg(rec)),
        ));
        rows.push(("PointSourceId".to_owned(), int(l.point_source_id(rec))));
        if header.point_format >= 6 {
            rows.push(("ScannerChannel".to_owned(), int(f.scanner_channel.into())));
        }
        if let Some(rgb) = l.rgb(rec).filter(|c| *c != [0; 3]) {
            rows.push(("RGB".to_owned(), DetailValue::Rgb(rgb)));
        }
        if let Some(nir) = l.nir(rec) {
            rows.push(("Infrared".to_owned(), int(nir)));
        }
        if l.user_data(rec) != 0 {
            rows.push(("UserData".to_owned(), int(l.user_data(rec).into())));
        }
        let extra = l.extra_bytes(rec);
        for dim in &header.extra_dims {
            let v = dim.decode_f64(extra);
            // Infinities too: JSON (the browser worker's wire) has no number for them.
            let value = match v.is_finite() {
                true => DetailValue::Float(v),
                false => DetailValue::NoData,
            };
            rows.push((dim.name.clone(), value));
        }
        rows
    }
}
