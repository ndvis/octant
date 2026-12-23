//! Files whose groups loop are refused, here told by their depth alone, as a loop is.

use hdf5_pure::{File, FileBuilder, FinishedGroup};

use super::groups::{refuse_loops, refuse_loops_within};
use crate::backends::array_file::ArrayFileBlockStore;
use crate::backends::netcdf::test_support::{TempNc, netcdf_lock};

const REFUSED: &str =
    "Not supported: too many groups, or groups that nest too deeply or link back to themselves";

/// A file of `depth` groups `name` inside each other.
fn nested(name: &str, depth: usize) -> Vec<u8> {
    let mut file = FileBuilder::new();
    let mut inner: Option<FinishedGroup> = None;
    for _ in 0..depth {
        let mut group = file.create_group(name);
        (group.create_dataset("v")).with_data(&[1.0f32]);
        if let Some(inner) = inner.take() {
            group.add_group(inner);
        }
        inner = Some(group.finish());
    }
    file.add_group(inner.expect("a group"));
    file.finish().expect("finish")
}

/// Opens a file of `depth` nested groups through netCDF-C and `hdf5-pure`.
fn open_nested(depth: usize) -> [Result<(), String>; 2] {
    let _lock = netcdf_lock();
    let nc = TempNc::new(&format!("nested_{depth}"));
    std::fs::write(&nc.0, nested("g", depth)).expect("write");
    [
        ArrayFileBlockStore::open_local,
        ArrayFileBlockStore::open_pure,
    ]
    .map(|open| open(nc.path()).map(|_| ()).map_err(|e| e.to_string()))
}

#[test]
fn groups_past_the_depth_limit_are_refused() {
    assert_eq!(
        open_nested(33),
        [Err(REFUSED.to_owned()), Err(REFUSED.to_owned())]
    );
}

#[test]
fn groups_within_the_depth_limit_open() {
    assert_eq!(open_nested(32), [Ok(()), Ok(())]);
}

#[test]
fn matlab_internals_are_passed_over() {
    let file = File::from_bytes(nested("#refs#", 33)).expect("open");
    let refused = |matlab| refuse_loops(&file, matlab).map_err(|e| e.to_string());
    assert_eq!(refused(true), Ok(()));
    assert_eq!(refused(false), Err(REFUSED.to_owned()));
}

#[test]
fn group_visit_budget_caps_wide_trees() {
    let mut builder = FileBuilder::new();
    for i in 0..5 {
        let mut group = builder.create_group(&format!("g{i}"));
        (group.create_dataset("v")).with_data(&[1.0f32]);
        builder.add_group(group.finish());
    }
    let file = File::from_bytes(builder.finish().expect("finish")).expect("open");
    let check = |limit| refuse_loops_within(&file, false, limit).map_err(|e| e.to_string());
    assert_eq!(check(5), Ok(()));
    assert_eq!(check(4), Err(REFUSED.to_owned()));
}
