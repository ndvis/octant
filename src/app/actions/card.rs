//! A variable as the Dimensions panel's info card presents it, for answers:
//! its top fields first (data type, path, units, description, shape,
//! dimensions, time, resolution, size, CRS), then every attribute but the
//! long name and units (said already), by key, values on one line. The
//! speaker reads only the attributes meant for people (`spoken_attributes`).

use std::collections::BTreeMap;

use super::outcome::VariableCard;
use crate::data::VariableInfo;
use crate::data::crs::{CrsRef, named};
use crate::i18n::number::Num;
use crate::i18n::{VariablesKey, filled, tr};

/// Characters of an attribute's value the speaker reads.
const SPOKEN_CHARS: usize = 120;

/// `var`'s card.
pub(super) fn card(var: &VariableInfo) -> VariableCard {
    let one_line = |v: &str| v.split_whitespace().collect::<Vec<_>>().join(" ");
    let sorted: BTreeMap<&str, &str> = (var.attributes.iter())
        .filter(|(k, _)| !matches!(k.as_str(), "long_name" | "units"))
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    VariableCard {
        lines: top_fields(var),
        attributes: sorted
            .into_iter()
            .map(|(k, v)| (k.to_string(), one_line(v)))
            .collect(),
    }
}

/// The info card's lines, in its order.
fn top_fields(var: &VariableInfo) -> Vec<String> {
    let line = |key: VariablesKey, value: &dyn std::fmt::Display| filled(tr(key), &[value]);
    let mut lines = vec![format!("[{}]", var.data_type)];
    if let Some(group) = var.group_path() {
        lines.push(format!(
            "{} {}",
            tr(VariablesKey::InfoPath),
            group.trim_matches('/')
        ));
    }
    lines.extend(var.units.iter().map(|u| line(VariablesKey::InfoUnits, u)));
    let long_name = var.long_name.iter();
    lines.extend(long_name.map(|l| line(VariablesKey::InfoDescription, l)));
    lines.push(line(VariablesKey::InfoShape, &format!("{:?}", var.shape)));
    let dims = format!("{:?}", var.dimension_names);
    lines.push(line(VariablesKey::InfoDimensions, &dims));
    if let (Some(start), Some(end)) = (&var.time_coverage_start, &var.time_coverage_end) {
        let day = |t: &str| t.split('T').next().unwrap_or(t).to_string();
        lines.push(filled(
            tr(VariablesKey::InfoTime),
            &[&day(start), &day(end)],
        ));
    }
    let resolution = var.temporal_resolution.iter();
    lines.extend(resolution.map(|r| line(VariablesKey::InfoResolution, r)));
    let size_mb = var.file_size as f64 / (1024.0 * 1024.0);
    let size = Num(format_args!("{size_mb:.2}")).to_string();
    lines.push(line(VariablesKey::InfoSize, &size));
    lines.extend(
        var.crs
            .as_ref()
            .map(|crs| line(VariablesKey::InfoCrs, &crs_name(var, crs))),
    );
    lines
}

/// The CRS as the info card names it, without resolving its unit.
fn crs_name(var: &VariableInfo, crs: &CrsRef) -> String {
    if let Some(name) = named(var) {
        return name.to_string();
    }
    match crs {
        CrsRef::Epsg(code) => format!("EPSG:{code}"),
        CrsRef::Geographic => "lon/lat".to_string(),
        CrsRef::Wkt(_) => "WKT".to_string(),
        CrsRef::Proj4(proj4) => (proj4.split_whitespace())
            .find_map(|t| t.strip_prefix("+proj="))
            .unwrap_or("proj4")
            .to_string(),
    }
}

/// Whether attribute `key` is kept for readers, not people: `_`-prefixed
/// ones such as `_FillValue`, `_ARRAY_DIMENSIONS` or `_zarrs`, and the
/// fill, coordinate and HDF5 dimension bookkeeping.
fn internal_attribute(key: &str) -> bool {
    key.starts_with('_')
        || matches!(
            key,
            "missing_value"
                | "coordinates"
                | "DIMENSION_LIST"
                | "REFERENCE_LIST"
                | "CLASS"
                | "NAME"
        )
}

/// The attributes the speaker reads: those meant for people, each value cut
/// to [`SPOKEN_CHARS`].
pub(super) fn spoken_attributes(card: &VariableCard) -> Vec<(&str, String)> {
    let people = card
        .attributes
        .iter()
        .filter(|(k, _)| !internal_attribute(k));
    people
        .map(|(k, v)| (k.as_str(), v.chars().take(SPOKEN_CHARS).collect()))
        .collect()
}
