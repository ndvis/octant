//! `GroupBudget`: a walk over groups that may loop through hard links ends, listing each
//! variable once per name it really has; unnamed dimensions are shared by length.

use hdf5_pure::{FileBuilder, FinishedGroup};

use super::PureReader;
use super::groups::{GroupBudget, MAX_GROUP_DEPTH, MAX_GROUPS};
use super::netcdf_c_files::equal_scales;
use super::test_files::{LOOPS, STRUCT_LOOP};
use crate::backends::array_file::reader::ArrayFileReader;
use crate::backends::las::test_files::MemSource;

/// The paths of the variables of the file `bytes` hold, sorted.
fn variables(bytes: Vec<u8>) -> Vec<String> {
    let reader = PureReader::open(MemSource(bytes), "test").expect("open");
    let mut paths: Vec<String> = reader.variables().into_iter().map(|v| v.path).collect();
    paths.sort();
    paths
}

/// `depth` groups `g` inside each other, each holding a dataset `v` of its own.
fn nested(depth: usize) -> Vec<u8> {
    let mut file = FileBuilder::new();
    let mut inner: Option<FinishedGroup> = None;
    for level in 0..depth {
        let mut group = file.create_group("g");
        (group.create_dataset("v")).with_data(&[level as f32, 1.0]);
        if let Some(inner) = inner.take() {
            group.add_group(inner);
        }
        inner = Some(group.finish());
    }
    file.add_group(inner.expect("a group"));
    file.finish().expect("finish")
}

#[test]
fn links_back_to_a_containing_group_are_not_followed() {
    // `alias` and `z` name one group, neither inside the other: both stay.
    let expected = ["a/d", "alias/wanted", "top", "z/wanted"];
    assert_eq!(variables(LOOPS.to_vec()), expected);
}

#[test]
fn a_matlab_struct_linking_back_to_itself_is_read_once() {
    let mut file = b"MATLAB 7.3 MAT-file".to_vec();
    file.resize(512, b' ');
    file.extend_from_slice(STRUCT_LOOP);
    assert_eq!(variables(file), ["s/x"]);
}

#[test]
fn nested_groups_alike_but_holding_other_data_are_all_read() {
    assert_eq!(variables(nested(3)), ["g/g/g/v", "g/g/v", "g/v"]);
}

#[test]
fn a_walk_stops_at_the_depth_limit() {
    let deepest = format!("{}v", "g/".repeat(MAX_GROUP_DEPTH));
    let found = variables(nested(MAX_GROUP_DEPTH + 1));
    assert_eq!(found.len(), MAX_GROUP_DEPTH);
    assert!(found.contains(&deepest));
}

#[test]
fn groups_deeper_than_the_limit_are_skipped() {
    let mut groups = GroupBudget::default();
    let deepest = vec!["g"; MAX_GROUP_DEPTH].join("/");
    let deeper = format!("{deepest}/g");
    assert!(groups.enter("g"));
    assert!(groups.enter(&deepest));
    assert!(!groups.enter(&deeper));
    assert_eq!(groups.skipped, [deeper]);
}

#[test]
fn a_walk_reads_at_most_the_group_limit() {
    let mut groups = GroupBudget::default();
    let read = (0..MAX_GROUPS + 2)
        .filter(|i| groups.enter(&format!("g{i}")))
        .count();
    assert_eq!(read, MAX_GROUPS);
    assert_eq!(
        groups.skipped,
        [format!("g{MAX_GROUPS}"), format!("g{}", MAX_GROUPS + 1)]
    );
}

#[test]
fn many_groups_side_by_side_are_all_read() {
    let mut file = FileBuilder::new();
    for i in 0..12_000 {
        let mut group = file.create_group(&format!("event{i}"));
        (group.create_dataset("v")).with_data(&[i as f32]);
        file.add_group(group.finish());
    }
    assert_eq!(variables(file.finish().expect("finish")).len(), 12_000);
}

#[test]
fn files_whose_groups_may_loop_are_kept_from_netcdf_c() {
    let open = |bytes| PureReader::open(MemSource(bytes), "test").expect("open");
    assert!(open(LOOPS.to_vec()).catalog.may_loop);
    assert!(open(nested(MAX_GROUP_DEPTH + 1)).catalog.may_loop);
    assert!(!open(nested(3)).catalog.may_loop);
    let mut scales = open(equal_scales());
    assert!(scales.better_in_netcdf_c());
    scales.catalog.may_loop = true;
    assert!(!scales.better_in_netcdf_c());
}

#[test]
fn unnamed_dimensions_of_one_length_share_a_name() {
    let mut file = FileBuilder::new();
    for (name, shape) in [
        ("frames", &[2, 3, 4][..]),
        ("mask", &[3, 4]),
        ("square", &[3, 3]),
    ] {
        let values = vec![0.0f32; shape.iter().product::<u64>() as usize];
        (file.create_dataset(name))
            .with_data(&values)
            .with_shape(shape);
    }
    let reader = PureReader::open(MemSource(file.finish().expect("finish")), "test").expect("open");
    let dims = |path: &str| -> Vec<String> {
        let var = reader.variable(path).expect(path);
        var.dims.into_iter().map(|(name, _)| name).collect()
    };
    assert_eq!(dims("frames"), ["dim_0", "dim_1", "dim_2"]);
    assert_eq!(dims("mask"), ["dim_1", "dim_2"]);
    assert_eq!(dims("square"), ["dim_1", "dim_3"]);
}
