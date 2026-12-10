//! A LAS/LAZ/COPC header as Octant's `DatasetMetadata`: one `Points(x,y,z)` variable whose
//! attributes list the point attributes to colour and size by.

use std::collections::HashMap;

use crate::data::{DatasetMetadata, VariableInfo};

use super::attributes::has_gps_time;
use super::classes::classification_flag_attrs;
use super::header::LasHeaderInfo;

impl LasHeaderInfo {
    /// The dataset `dataset_name`, listing `point_attributes` as the variables the points
    /// can be coloured and sized by.
    pub fn to_dataset_metadata(
        &self,
        dataset_name: &str,
        point_attributes: &[String],
    ) -> DatasetMetadata {
        let store_type = if self.is_copc() {
            "COPC"
        } else if self.is_compressed {
            "LAZ"
        } else {
            "LAS"
        };
        DatasetMetadata {
            name: dataset_name.to_owned(),
            store_type: store_type.to_owned(),
            variables: vec![self.points_variable(point_attributes)],
            dimension_coordinates: HashMap::new(),
            ome: None,
        }
    }

    /// The file's global attributes: version, format, encoding, software, scales, CRS.
    fn global_attributes(&self) -> HashMap<String, String> {
        let mut global = HashMap::new();
        let mut put = |k: &str, v: String| {
            global.insert(k.to_owned(), v);
        };
        put(
            "las_version",
            format!("{}.{}", self.version_major, self.version_minor),
        );
        put("point_format", self.point_format.to_string());
        put("point_count", self.point_count.to_string());
        put("global_encoding", format!("0x{:04x}", self.global_encoding));
        put("gps_time_kind", self.gps_time_kind.label().to_owned());
        if !self.system_identifier.is_empty() {
            put("system_identifier", self.system_identifier.clone());
        }
        if !self.generating_software.is_empty() {
            put("generating_software", self.generating_software.clone());
        }
        if self.creation_year > 0 {
            let date = format!("{}-day{:03}", self.creation_year, self.creation_day);
            put("creation_date", date);
        }
        put("scales", fmt3(self.scales, None));
        put("offsets", fmt3(self.offsets, None));
        if let Some(crs_summary) = self.crs.summary() {
            put("crs", crs_summary);
        }
        if let Some(copc) = &self.copc_info {
            put("copc_spacing", format!("{:.4}", copc.spacing));
        }
        global
    }

    /// The single `Points(x,y,z)` variable; every per-point attribute (`Z`, `Classification`,
    /// `Intensity`, ..., extra bytes) is listed in `point_attributes` and chosen in Settings.
    fn points_variable(&self, point_attributes: &[String]) -> VariableInfo {
        let z_unit = self.crs.vertical_unit.as_deref();
        let mut attributes = self.global_attributes();
        self.crs.write_attributes(&mut attributes);
        let mut put = |k: &str, v: String| {
            attributes.insert(k.to_owned(), v);
        };
        if let Some(u) = z_unit {
            put("units", u.to_owned());
        }
        put("long_name", "Scattered 3D points (X, Y, Z)".to_owned());
        for (axis, name) in ["origin_x", "origin_y", "origin_z"].into_iter().enumerate() {
            put(name, format!("{:.6}", self.bbox_min[axis]));
        }
        put("bbox_min", fmt3(self.bbox_min, Some(6)));
        put("bbox_max", fmt3(self.bbox_max, Some(6)));
        let (values, meanings) = classification_flag_attrs(self.point_format);
        put("flag_values", values);
        put("flag_meanings", meanings);
        if has_gps_time(self.point_format) {
            put("gps_time_kind", self.gps_time_kind.label().to_owned());
        }
        put("point_attributes", point_attributes.join(","));
        if !self.extra_dims.is_empty() {
            let extras: Vec<String> = (self.extra_dims.iter())
                .map(|e| format!("{} ({})", e.name, e.data_type.dtype_name()))
                .collect();
            put("extra_dimensions", extras.join(", "));
        }
        VariableInfo {
            name: "Points(x,y,z)".to_owned(),
            data_type: "float32x3".to_owned(),
            shape: vec![self.point_count],
            dimension_names: vec!["point".to_owned()],
            chunk_shape: vec![self.chunk_points()],
            shard_shape: None,
            file_size: self.file_size,
            units: z_unit.map(str::to_owned),
            long_name: Some("Scattered 3D points (X, Y, Z)".to_owned()),
            attributes,
            ..Default::default()
        }
    }

    /// Points per LAZ chunk (50 000 for uncompressed files), at most the file's count.
    fn chunk_points(&self) -> u64 {
        (self.laz_vlr.as_ref())
            .map(|v| u64::from(v.chunk_size()))
            .filter(|&c| c > 0 && c != u64::from(u32::MAX))
            .unwrap_or(50_000)
            .min(self.point_count.max(1))
    }
}

/// `[a, b, c]`, with `decimals` when given.
fn fmt3(v: [f64; 3], decimals: Option<usize>) -> String {
    match decimals {
        Some(d) => format!("[{:.d$}, {:.d$}, {:.d$}]", v[0], v[1], v[2]),
        None => format!("[{}, {}, {}]", v[0], v[1], v[2]),
    }
}
