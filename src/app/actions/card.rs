//! A variable's attributes formatted for answers and the speaker: every
//! attribute except `long_name` and `units` (said in the title), with values
//! collapsed onto one line. The speaker reads only the attributes meant for
//! people (`spoken_attributes`).

use super::outcome::VariableCard;
use crate::data::VariableInfo;
use crate::data::metadata::format::attributes;

/// `var`'s card.
pub(super) fn card(var: &VariableInfo) -> VariableCard {
    let one_line = |v: &str| v.split_whitespace().collect::<Vec<_>>().join(" ");
    VariableCard {
        attributes: (attributes(var).into_iter())
            .filter(|(k, _)| !matches!(k.as_str(), "long_name" | "units"))
            .map(|(k, v)| (k, one_line(&v)))
            .collect(),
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

/// The attributes the speaker reads: those meant for people, non-empty, in
/// full (never truncated).
pub(super) fn spoken_attributes(card: &VariableCard) -> Vec<(&str, &str)> {
    card.attributes
        .iter()
        .filter(|(k, v)| !internal_attribute(k) && !v.trim().is_empty())
        .map(|(k, v)| (k.as_str(), v.trim()))
        .collect()
}

/// Replaces underscores with spaces and collapses repeated whitespace so
/// identifiers read naturally aloud instead of spelling "underscore".
pub(super) fn speakable_name(text: &str) -> String {
    text.replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Expands common CF scientific units into spoken words so the speaker
/// pronounces them naturally instead of spelling raw symbols.
pub(super) fn spoken_unit(unit: &str) -> String {
    match unit.trim() {
        "K" | "kelvin" => "kelvin".to_string(),
        "degC" | "deg_C" | "degree_C" | "degrees_C" | "degree_Celsius" | "degrees_Celsius"
        | "°C" => "degrees Celsius".to_string(),
        "degF" | "deg_F" | "degree_F" | "degrees_F" | "degree_Fahrenheit"
        | "degrees_Fahrenheit" | "°F" => "degrees Fahrenheit".to_string(),
        "m/s" | "m s-1" | "m s^-1" => "meters per second".to_string(),
        "km/h" | "km h-1" => "kilometers per hour".to_string(),
        "hPa" => "hectopascals".to_string(),
        "Pa" => "pascals".to_string(),
        "W/m2" | "W m-2" | "W m^-2" => "watts per square meter".to_string(),
        "kg m-2 s-1" | "kg/m2/s" => "kilograms per square meter per second".to_string(),
        "kg m-2" | "kg/m2" => "kilograms per square meter".to_string(),
        "kg/kg" | "kg kg-1" => "kilograms per kilogram".to_string(),
        "mm/day" | "mm d-1" => "millimeters per day".to_string(),
        "mm/h" | "mm h-1" => "millimeters per hour".to_string(),
        "m" => "meters".to_string(),
        "km" => "kilometers".to_string(),
        "mm" => "millimeters".to_string(),
        "%" => "percent".to_string(),
        other => speakable_name(other),
    }
}
