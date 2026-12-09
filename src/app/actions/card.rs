//! A variable as the Dimensions panel's info card presents it, for answers:
//! its overview (with path and CRS), then its attributes but the long name
//! and units (said already), values on one line. The speaker reads only the
//! attributes meant for people (`spoken_attributes`).

use super::outcome::VariableCard;
use crate::data::VariableInfo;
use crate::data::crs::{CrsRef, named};
use crate::data::metadata::format::{attributes, overview};
use crate::i18n::{VariablesKey, filled, tr};

/// Characters of an attribute's value the speaker reads.
const SPOKEN_CHARS: usize = 120;

/// `var`'s card.
pub(super) fn card(var: &VariableInfo) -> VariableCard {
    let one_line = |v: &str| v.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut lines = overview(var);
    if let Some(group) = var.group_path() {
        let path = format!("{} {}", tr(VariablesKey::InfoPath), group.trim_matches('/'));
        lines.insert(1, path);
    }
    let crs = var.crs.as_ref().map(|crs| crs_name(var, crs));
    lines.extend(crs.map(|c| filled(tr(VariablesKey::InfoCrs), &[&c])));
    VariableCard {
        lines,
        attributes: (attributes(var).into_iter())
            .filter(|(k, _)| !matches!(k.as_str(), "long_name" | "units"))
            .map(|(k, v)| (k, one_line(&v)))
            .collect(),
    }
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
