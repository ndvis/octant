//! CRS extraction from LAS VLRs (`LASF_Projection`).
//!
//! Supports:
//! - Record ID 2112: OGC Math Transform WKT string (`crs_wkt`).
//! - Record ID 34735: GeoTIFF GeoKeyDirectoryTag (EPSG fallback for LAS <= 1.3).

use std::collections::HashMap;

/// Extracted CRS metadata from LAS projection VLRs.
#[derive(Debug, Clone, Default)]
pub struct LasCrs {
    /// Raw WKT string from `LASF_Projection` / 2112, if present.
    pub wkt: Option<String>,
    /// EPSG code extracted from GeoTIFF GeoKeys (`LASF_Projection` / 34735), if present.
    pub epsg: Option<u32>,
    /// Vertical unit symbol if determinable from the WKT or GeoKeys (e.g. `"m"`, `"ft"`).
    pub vertical_unit: Option<String>,
}

impl LasCrs {
    /// Extracts CRS information from raw LAS VLRs `(user_id, record_id, data)`.
    pub fn from_vlrs<'a>(vlrs: impl Iterator<Item = (&'a str, u16, &'a [u8])>) -> Self {
        let mut crs = Self::default();
        for (user_id, record_id, data) in vlrs {
            if !user_id.eq_ignore_ascii_case("LASF_Projection") {
                continue;
            }
            match record_id {
                2112 => {
                    let trimmed = super::bytes::trim_nul(data);
                    if !trimmed.is_empty() {
                        crs.vertical_unit = extract_wkt_unit(trimmed);
                        crs.wkt = Some(trimmed.to_owned());
                    }
                }
                34735 if crs.epsg.is_none() => {
                    let (epsg, unit) = parse_geokey_directory(data);
                    crs.epsg = epsg;
                    if crs.vertical_unit.is_none() {
                        crs.vertical_unit = unit;
                    }
                }
                _ => {}
            }
        }
        crs
    }

    /// Writes CRS attributes onto a variable or dataset attribute map so `data::crs::discover`
    /// picks them up automatically.
    pub fn write_attributes(&self, attrs: &mut HashMap<String, String>) {
        if let Some(wkt) = &self.wkt {
            attrs.insert("crs_wkt".into(), wkt.clone());
        }
        if let Some(epsg) = self.epsg {
            attrs.insert("proj:code".into(), format!("EPSG:{epsg}"));
        }
    }

    /// Human-readable summary for global dataset attributes.
    pub fn summary(&self) -> Option<String> {
        if let Some(wkt) = &self.wkt {
            if let Some(name) = crate::data::crs::wkt_name(wkt) {
                return Some(name.to_owned());
            }
            return Some("WKT".into());
        }
        self.epsg.map(|code| format!("EPSG:{code}"))
    }
}

/// Parses a GeoTIFF GeoKeyDirectoryTag (array of little-endian `u16`s).
/// Returns `(epsg_code, vertical_unit)`.
fn parse_geokey_directory(data: &[u8]) -> (Option<u32>, Option<String>) {
    if data.len() < 8 {
        return (None, None);
    }
    let u16_at = |idx: usize| -> Option<u16> {
        let off = idx.checked_mul(2)?;
        let s = data.get(off..off + 2)?;
        Some(u16::from_le_bytes([s[0], s[1]]))
    };
    let Some(num_keys) = u16_at(3).map(usize::from) else {
        return (None, None);
    };
    let mut projected_epsg = None;
    let mut geographic_epsg = None;
    let mut linear_unit = None;
    let mut vertical_unit = None;

    for i in 0..num_keys {
        let base = 4 + i * 4;
        let (Some(key_id), Some(tiff_tag_loc), Some(count), Some(value_offset)) = (
            u16_at(base),
            u16_at(base + 1),
            u16_at(base + 2),
            u16_at(base + 3),
        ) else {
            break;
        };
        if tiff_tag_loc != 0 || count != 1 {
            continue;
        }
        match key_id {
            // ProjectedCSTypeGeoKey
            3072 if value_offset != 32767 => projected_epsg = Some(u32::from(value_offset)),
            // GeographicTypeGeoKey
            2048 if value_offset != 32767 => geographic_epsg = Some(u32::from(value_offset)),
            // ProjLinearUnitsGeoKey
            3076 => linear_unit = geokey_linear_unit(value_offset),
            // VerticalUnitsGeoKey
            4099 => vertical_unit = geokey_linear_unit(value_offset),
            _ => {}
        }
    }
    (
        projected_epsg.or(geographic_epsg),
        vertical_unit.or(linear_unit),
    )
}

fn geokey_linear_unit(code: u16) -> Option<String> {
    match code {
        9001 => Some("m".into()),
        9002 => Some("ft".into()),
        9003 => Some("US_survey_ft".into()),
        _ => None,
    }
}

/// Extracts a vertical or linear unit symbol from a WKT string (`UNIT["metre",...]`, `LENGTHUNIT[...]`).
fn extract_wkt_unit(wkt: &str) -> Option<String> {
    // Check vertical CS unit first if compound, else projected linear unit.
    let search_area = wkt
        .rfind("VERT_CS[")
        .or_else(|| wkt.rfind("VERTCRS["))
        .map(|i| &wkt[i..])
        .unwrap_or(wkt);
    let unit_pos = search_area
        .rfind("LENGTHUNIT[\"")
        .or_else(|| search_area.rfind("UNIT[\""))?;
    let after = &search_area[unit_pos..];
    let (_, rest) = after.split_once("[\"")?;
    let (name, _) = rest.split_once('"')?;
    let lower = name.to_ascii_lowercase();
    if lower.contains("metre") || lower.contains("meter") {
        Some("m".into())
    } else if lower.contains("us") && lower.contains("foot") {
        Some("US_survey_ft".into())
    } else if lower.contains("foot") || lower.contains("feet") {
        Some("ft".into())
    } else {
        None
    }
}
