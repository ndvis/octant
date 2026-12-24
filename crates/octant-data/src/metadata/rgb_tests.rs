use super::rgb::{rgb_name, rgb_parts};
use super::{CoordValues, DatasetMetadata, VariableInfo};
use crate::multiscale::{ScaleLevel, try_link};

fn var(name: &str, shape: &[u64]) -> VariableInfo {
    VariableInfo {
        name: name.into(),
        shape: shape.to_vec(),
        chunk_shape: shape.to_vec(),
        dimension_names: vec!["y".into(), "x".into()],
        ..Default::default()
    }
}

/// `a`, `b` and `c` of 8 x 8, each with a level of 4 x 4 but `c`'s last (of 2 x 2).
fn leveled(c_level: u64) -> DatasetMetadata {
    let mut meta = DatasetMetadata::default();
    for (name, n) in [("a", 4), ("b", 4), ("c", c_level)] {
        let path = format!("low/{name}");
        let level = |path: &str, n: u64| ScaleLevel {
            path: path.into(),
            shape: vec![n, n],
            factor: vec![8.0 / n as f64; 2],
            offset: vec![0.0; 2],
        };
        let mut vars = [var(name, &[8, 8]), var(&path, &[n, n])];
        let levels = vec![level(name, 8), level(&path, n)];
        try_link(
            name.into(),
            vars[0].dimension_names.clone(),
            levels,
            &mut vars,
        );
        meta.variables.extend(vars);
    }
    meta
}

#[test]
fn names_read_back_and_others_hold_no_parts() {
    let parts = ["10m/B04", "f(x)", "B02"];
    assert_eq!(rgb_parts(&rgb_name(parts)), Some(parts));
    for name in [
        "B04",
        "rgb(a,b)",
        "rgb(a,b,c,d)",
        "rgb(a,,c)",
        "rgb(a,b,c",
        "rgb",
    ] {
        assert_eq!(rgb_parts(name), None, "{name}");
    }
}

#[test]
fn only_variables_on_one_grid_are_grouped_and_combined() {
    let mut banded = var("raster", &[3, 8]);
    banded.dimension_names[0] = "band".into();
    let mut meta = DatasetMetadata {
        variables: vec![
            var("g/a", &[8, 8]),
            banded,
            var("g/b", &[8, 8]),
            var("small", &[4, 4]),
            var("x,y", &[8, 8]),
        ],
        ..Default::default()
    };
    assert_eq!(meta.rgb_groups(), [[0, 2]]);
    assert_eq!(meta.add_rgb([0, 2, 3]), None, "another grid");
    assert_eq!(meta.add_rgb([0, 2, 1]), None, "bands of its own");
    assert_eq!(meta.add_rgb([0, 2, 9]), None, "no such variable");
    assert_eq!(meta.variables.len(), 5);

    let y = CoordValues::from_labels(vec!["north".into()]);
    let late = |meta: &mut DatasetMetadata| {
        (meta.dimension_coordinates).extend(y.clone().map(|y| ("g/a/y".to_string(), y)));
    };
    assert_eq!(meta.add_rgb([0, 2, 2]), Some(5), "behind the others");
    assert_eq!(meta.add_rgb([0, 2, 2]), Some(5), "once");
    late(&mut meta);
    let rgb = &meta.variables[5];
    assert_eq!(rgb.name, "rgb(g/a,g/b,g/b)");
    assert_eq!(
        (rgb.leaf_name(), rgb.display_group()),
        ("rgb(g/a,g/b,g/b)", "")
    );
    assert_eq!(rgb.shape, [3, 8, 8]);
    assert_eq!(rgb.chunk_shape, [1, 8, 8]);
    assert_eq!(rgb.dimension_names, ["band", "y", "x"]);
    let labels = |dim| meta.get_dim_coords(Some(&rgb.name), dim)?.labels();
    assert_eq!(labels("band"), Some(&["a", "b", "b"].map(String::from)[..]));
    assert_eq!(
        labels("y"),
        Some(&["north".to_string()][..]),
        "its first part's"
    );
    assert_eq!(meta.rgb_groups(), [[0, 2]], "never a part itself");
    assert_eq!(meta.build_variable_tree().total_variable_count(), 5);
}

#[test]
fn empty_chunk_shape_and_empty_tiff_long_name_stay_clean() {
    let mut a = var("g/band_1", &[4, 4]);
    a.chunk_shape.clear();
    a.long_name = Some(String::new());
    let mut b = var("g/band_2", &[4, 4]);
    b.chunk_shape.clear();
    b.long_name = Some("Green".into());
    let mut meta = DatasetMetadata {
        store_type: "GeoTIFF".into(),
        variables: vec![a, b],
        ..Default::default()
    };
    let idx = meta.add_rgb([0, 1, 1]).expect("one grid");
    let rgb = &meta.variables[idx];
    assert!(rgb.chunk_shape.is_empty(), "{:?}", rgb.chunk_shape);
    let labels = meta
        .get_dim_coords(Some(&rgb.name), "band")
        .and_then(|c| c.labels());
    assert_eq!(
        labels,
        Some(&["band_1", "Green", "Green"].map(String::from)[..])
    );
}

#[test]
fn levels_are_combined_when_every_part_has_them() {
    let mut meta = leveled(4);
    assert_eq!(meta.add_rgb([0, 2, 4]), Some(6));
    let set = &meta.variables[6].stack_base().expect("a stack").set;
    let paths: Vec<_> = set.levels.iter().map(|l| l.path.as_str()).collect();
    assert_eq!(paths, ["rgb(a,b,c)", "rgb(low/a,low/b,low/c)"]);
    assert_eq!(set.levels[1].factor, [1.0, 2.0, 2.0]);
    assert_eq!(meta.variables[7].name, paths[1]);
    assert_eq!(meta.variables[7].shape, [3, 4, 4]);
    assert!(meta.variables[7].is_coarser_level());

    let mut meta = leveled(2);
    assert_eq!(meta.add_rgb([0, 2, 4]), Some(6));
    assert_eq!(meta.variables.len(), 7, "level 0 alone");
    assert_eq!(meta.variables[6].multiscale, None);
}

#[test]
fn a_retained_tree_drops_the_emptied_groups() {
    let vars = ["a/b/red", "a/b/mask", "a/qa/mask", "c/mask"].map(|name| var(name, &[4, 4]));
    let mut tree = DatasetMetadata::build_tree_from_variables(&vars);
    tree.retain(&|idx| idx == 0);
    let only = DatasetMetadata::build_tree_from_variables(&vars[..1]);
    assert_eq!(tree, only);
}

#[test]
fn a_compacted_tree_joins_folders_leading_to_one() {
    let vars = ["a/b/red", "a/b/c/d/mask", "a/b/e/mask"].map(|name| var(name, &[4, 4]));
    let mut tree = DatasetMetadata::build_tree_from_variables(&vars);
    tree.compact();
    let [ab] = tree.subgroups.as_slice() else {
        panic!("{tree:?}");
    };
    assert_eq!((ab.display_name(), ab.full_path.as_str()), ("a/b", "a/b"));
    let inner = ab
        .subgroups
        .iter()
        .map(|g| (g.display_name(), &*g.full_path));
    assert_eq!(
        inner.collect::<Vec<_>>(),
        [("c/d", "a/b/c/d"), ("e", "a/b/e")]
    );
    assert_eq!(tree.total_variable_count(), 3);
}

#[test]
fn units_are_kept_only_when_every_part_has_them() {
    let with_units = |name: &str, units: &str| {
        let mut v = var(name, &[4, 4]);
        v.units = Some(units.into());
        v.attributes.insert("units".into(), units.into());
        v
    };
    let mut only_field = var("t2m", &[4, 4]);
    only_field.units = Some("K".into());
    let mut meta = DatasetMetadata {
        variables: vec![
            with_units("t", "K"),
            with_units("skt", "K"),
            with_units("sp", "Pa"),
            only_field,
        ],
        ..Default::default()
    };
    let mut units = |picks| {
        let idx = meta.add_rgb(picks).expect("one grid");
        let rgb = &meta.variables[idx];
        (rgb.units.clone(), rgb.attributes.get("units").cloned())
    };
    assert_eq!(units([0, 1, 0]), (Some("K".into()), Some("K".into())));
    assert_eq!(units([3, 3, 3]), (Some("K".into()), None));
    assert_eq!(units([0, 1, 2]), (None, None));
}
