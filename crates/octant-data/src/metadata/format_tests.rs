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
fn overview_uses_long_name_or_name_without_description_label() {
    assert_eq!(
        overview(&var(&[])),
        [
            "[float32]",
            "Air temperature",
            "Units: K",
            "Shape: 3, 4",
            "Dimensions: lat, lon",
            "Size: 0.00 MB"
        ]
    );
    let mut unnamed = var(&[]);
    unnamed.name = "group/t2m".into();
    unnamed.long_name = None;
    assert_eq!(overview(&unnamed)[1], "t2m");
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

#[test]
fn numeric_attribute_keys_sort_naturally() {
    let v = var(&[
        ("1", "Evergreen"),
        ("10", "Grasslands"),
        ("11", "Wetlands"),
        ("17", "Water"),
        ("2", "Broadleaf"),
        ("9", "Savannas"),
    ]);
    let keys: Vec<String> = attributes(&v).into_iter().map(|(k, _)| k).collect();
    assert_eq!(keys, ["1", "2", "9", "10", "11", "17"]);
}
