//! A variable's details formatted for people, shared by the Dimensions
//! panel, the colorbar's attributes popup, answers and the speaker.

use std::cmp::Ordering;

use super::VariableInfo;
use crate::i18n::number::Num;
use crate::i18n::{VariablesKey, filled, tr};

/// Attributes read first, in this order; the rest follow by key.
const FIRST: [&str; 5] = [
    "long_name",
    "standard_name",
    "description",
    "units",
    "comment",
];

/// The variable's overview lines, in reading order: data type, long name,
/// units, shape, dimensions, time span, resolution and size. Path and CRS
/// are left to callers (the panel draws them as widgets).
pub fn overview(var: &VariableInfo) -> Vec<String> {
    let line = |key: VariablesKey, value: &dyn std::fmt::Display| filled(tr(key), &[value]);
    let join = |items: &mut dyn Iterator<Item = String>| items.collect::<Vec<_>>().join(", ");
    let mut lines = vec![format!("[{}]", var.data_type)];
    let long_name = var.long_name.iter();
    lines.extend(long_name.map(|l| line(VariablesKey::InfoDescription, l)));
    lines.extend(var.units.iter().map(|u| line(VariablesKey::InfoUnits, u)));
    let shape = join(&mut var.shape.iter().map(|n| n.to_string()));
    lines.push(line(VariablesKey::InfoShape, &shape));
    let dims = join(&mut var.dimension_names.iter().cloned());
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
    lines
}

/// The variable's attributes as (key, value): [`FIRST`] ones first, then
/// the rest by key, `_`-prefixed (reader bookkeeping) last. `flag_values`
/// and `flag_meanings` become one `classes` pair ("1: forest, 2: water",
/// by value); list values lose their brackets and quotes ("a, b").
pub fn attributes(var: &VariableInfo) -> Vec<(String, String)> {
    let classes = classes(var);
    let has_classes = classes.is_some();
    let merged = |k: &str| has_classes && matches!(k, "flag_values" | "flag_meanings");
    let mut pairs: Vec<(String, String)> = (var.attributes.iter())
        .filter(|(k, _)| !merged(k))
        .map(|(k, v)| (k.clone(), clean(v)))
        .chain(classes.map(|c| ("classes".to_string(), c)))
        .collect();
    pairs.sort_by(|(a, _), (b, _)| rank(a).cmp(&rank(b)).then_with(|| a.cmp(b)));
    pairs
}

/// Where key `k` sorts: [`FIRST`] by position, then classes, the rest, and
/// `_`-prefixed keys.
fn rank(k: &str) -> usize {
    match FIRST.iter().position(|f| *f == k) {
        Some(i) => i,
        None if k == "classes" => FIRST.len(),
        None if k.starts_with('_') => FIRST.len() + 2,
        None => FIRST.len() + 1,
    }
}

/// `flag_values` paired with `flag_meanings` and ordered by value; `None`
/// unless both are there with as many entries.
fn classes(var: &VariableInfo) -> Option<String> {
    let values = items(var.attributes.get("flag_values")?);
    let meanings = items(var.attributes.get("flag_meanings")?);
    if values.len() != meanings.len() || values.is_empty() {
        return None;
    }
    let mut pairs: Vec<(&str, &str)> = values.into_iter().zip(meanings).collect();
    let number = |v: &str| {
        v.trim_end_matches(|c: char| c.is_ascii_alphabetic())
            .parse::<f64>()
    };
    pairs.sort_by(|(a, _), (b, _)| match (number(a), number(b)) {
        (Ok(a), Ok(b)) => a.total_cmp(&b),
        _ => Ordering::Equal,
    });
    let said = pairs
        .iter()
        .map(|(v, m)| format!("{v}: {}", m.replace('_', " ")));
    Some(said.collect::<Vec<_>>().join(", "))
}

/// The entries of a list value: `[1, 2]`, `["a","b"]` or `a b`.
fn items(value: &str) -> Vec<&str> {
    let inner = value.trim().trim_start_matches('[').trim_end_matches(']');
    (inner.split([',', ' ']))
        .map(|s| s.trim().trim_matches('"'))
        .filter(|s| !s.is_empty())
        .collect()
}

/// `value` without the brackets and quotes lists and strings carry from
/// their reader (Rust `Debug` or JSON text); anything else unchanged.
fn clean(value: &str) -> String {
    let v = value.trim();
    if let Some(inner) = v.strip_prefix('[').and_then(|v| v.strip_suffix(']'))
        && !inner.contains(['[', '{'])
    {
        let parts = inner.split(',').map(|s| s.trim().trim_matches('"'));
        return parts.collect::<Vec<_>>().join(", ");
    }
    let unquoted = v.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
    unquoted.unwrap_or(value).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(attributes: &[(&str, &str)]) -> VariableInfo {
        VariableInfo {
            data_type: "float32".into(),
            shape: vec![3, 4],
            dimension_names: vec!["lat".into(), "lon".into()],
            units: Some("K".into()),
            long_name: Some("Air temperature".into()),
            attributes: (attributes.iter())
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn overview_reads_names_before_numbers_and_lists_without_brackets() {
        assert_eq!(
            overview(&var(&[])),
            [
                "[float32]",
                "Description: Air temperature",
                "Units: K",
                "Shape: 3, 4",
                "Dimensions: lat, lon",
                "Size: 0.00 MB"
            ]
        );
    }

    #[test]
    fn attributes_put_names_first_classes_merged_and_bookkeeping_last() {
        let v = var(&[
            ("_FillValue", "nan"),
            ("history", "made"),
            ("units", "1"),
            ("flag_values", "[3, 1, 2]"),
            ("flag_meanings", "water evergreen_forest ice"),
            ("long_name", "\"Land cover\""),
            ("valid_range", "[1,3]"),
        ]);
        let pairs = attributes(&v);
        let pairs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (&**k, &**v)).collect();
        assert_eq!(
            pairs,
            [
                ("long_name", "Land cover"),
                ("units", "1"),
                ("classes", "1: evergreen forest, 2: ice, 3: water"),
                ("history", "made"),
                ("valid_range", "1, 3"),
                ("_FillValue", "nan"),
            ]
        );
    }

    #[test]
    fn unmatched_flags_stay_as_they_are() {
        let v = var(&[("flag_values", "[1, 2]"), ("flag_meanings", "one")]);
        let keys: Vec<String> = attributes(&v).into_iter().map(|(k, _)| k).collect();
        assert_eq!(keys, ["flag_meanings", "flag_values"]);
    }
}
