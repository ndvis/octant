//! Which reader a local file goes to on the desktop: HDF5 not written through netCDF-4 to
//! `hdf5-pure`, since netCDF-C fails on (and the `netcdf` crate panics over) attributes it
//! cannot describe, and aborts on some files.

use hdf5_pure::{AttrValue, FileBuilder};

use super::ArrayFileBlockStore;
use super::reader::ArrayFileReader;
use super::store_desktop::{is_pure_only, with_netcdf_c};
use crate::backends::netcdf::pure::netcdf_c_files::{
    equal_scales, external_values, latin1_type_name,
};
use crate::backends::netcdf::pure::test_files::virtual_dataset;
use crate::backends::netcdf::test_support::{TempNc, netcdf_lock};
use crate::blocks::BlockStore;
use crate::slice_request::SliceRequest;

/// A plain HDF5 file holding a 2 x 3 dataset `v`, with `root` attributes on its root.
fn plain_hdf5(nc: &TempNc, root: &[(&str, AttrValue)]) {
    let mut builder = FileBuilder::new();
    for (name, value) in root {
        builder.set_attr(name, value.clone());
    }
    (builder.create_dataset("v"))
        .with_data(&[1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0])
        .with_shape(&[2, 3]);
    std::fs::write(&nc.0, builder.finish().expect("finish")).expect("write");
}

#[test]
fn plain_hdf5_goes_to_hdf5_pure_and_opens() {
    let nc = TempNc::new("plain_hdf5");
    plain_hdf5(&nc, &[("title", AttrValue::String("plain".into()))]);
    assert!(is_pure_only(&nc.0));
    let store = ArrayFileBlockStore::open_local(nc.path()).expect("open");
    let meta = store.inspect().expect("inspect");
    let names: Vec<String> = meta.variables.into_iter().map(|v| v.name).collect();
    assert_eq!(names, ["v"]);
}

#[test]
fn virtual_datasets_are_read_through_netcdf_c() {
    let _lock = netcdf_lock();
    let nc = TempNc::new("virtual_hdf5");
    std::fs::write(&nc.0, virtual_dataset()).expect("write");
    assert!(is_pure_only(&nc.0));
    let store = ArrayFileBlockStore::open_local(nc.path()).expect("open");
    let block = store
        .fetch_block(&SliceRequest::full_range("v", &[2, 3]))
        .expect("block");
    assert_eq!(&*block.values, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
}

/// The values of the 2 x 3 variable `v`.
fn values(store: &ArrayFileBlockStore) -> Vec<f32> {
    let request = SliceRequest::full_range("v", &[2, 3]);
    store.fetch_block(&request).expect("block").values.to_vec()
}

#[test]
fn values_in_another_file_are_read_through_netcdf_c() {
    let _lock = netcdf_lock();
    let (nc, raw) = (TempNc::new("external_hdf5"), TempNc::new("external_raw"));
    let expected = [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0];
    std::fs::write(&raw.0, expected.map(f32::to_le_bytes).concat()).expect("raw");
    std::fs::write(&nc.0, external_values(raw.path())).expect("write");
    assert!(is_pure_only(&nc.0));
    let store = ArrayFileBlockStore::open_local(nc.path()).expect("open");
    assert_eq!(values(&store), expected);
}

#[test]
fn dimension_scales_of_one_length_name_their_dimensions() {
    let _lock = netcdf_lock();
    let nc = TempNc::new("scales_hdf5");
    std::fs::write(&nc.0, equal_scales()).expect("write");
    assert!(is_pure_only(&nc.0));
    let store = ArrayFileBlockStore::open_local(nc.path()).expect("open");
    let meta = store.inspect().expect("inspect");
    let v = meta.variables.iter().find(|v| v.name == "v").expect("v");
    assert_eq!(v.dimension_names, ["lat", "lon"]);
}

#[test]
fn a_file_hdf5_pure_fails_on_is_read_through_netcdf_c() {
    let _lock = netcdf_lock();
    let nc = TempNc::new("latin1_hdf5");
    std::fs::write(&nc.0, latin1_type_name()).expect("write");
    assert!(is_pure_only(&nc.0));
    let refused = ArrayFileBlockStore::open_pure(nc.path()).map_err(|e| e.to_string());
    let why = refused.expect_err("hdf5-pure refuses it");
    assert!(why.contains("is not UTF-8"), "{why}");
    let store = ArrayFileBlockStore::open_local(nc.path()).expect("open");
    assert_eq!(values(&store), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
}

#[test]
fn a_file_written_again_is_read_anew() {
    let (nc, next) = (TempNc::new("rewritten"), TempNc::new("rewritten_next"));
    let write = |path: &std::path::Path, first: f32| {
        let mut builder = FileBuilder::new();
        (builder.create_dataset("v"))
            .with_data(&[first, 2.0, 3.0, 4.0, 5.0, 6.0])
            .with_shape(&[2, 3])
            .with_chunks(&[1, 3]);
        std::fs::write(path, builder.finish().expect("finish")).expect("write");
    };
    write(&nc.0, 1.0);
    let store = ArrayFileBlockStore::open_local(nc.path()).expect("open");
    assert_eq!(values(&store), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    write(&nc.0, 10.0);
    assert_eq!(values(&store), [10.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    write(&next.0, 20.0);
    std::fs::rename(&next.0, &nc.0).expect("rename");
    assert_eq!(values(&store), [20.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
}

#[test]
fn hdf5_marked_as_netcdf4_stays_with_netcdf_c() {
    let nc = TempNc::new("marked_hdf5");
    let marker = AttrValue::String("version=2,netcdf=4.9.2,hdf5=1.14.6".into());
    plain_hdf5(&nc, &[("_NCProperties", marker)]);
    assert!(!is_pure_only(&nc.0));
}

#[test]
fn netcdf4_files_stay_with_netcdf_c() {
    let _lock = netcdf_lock();
    let nc = TempNc::new("routing_nc4");
    {
        let mut file = netcdf::create(&nc.0).expect("create");
        file.add_dimension("x", 3).expect("dim");
        file.add_variable::<f32>("v", &["x"]).expect("var");
    }
    assert!(!is_pure_only(&nc.0));
}

#[test]
fn files_hdf5_pure_cannot_read_stay_with_netcdf_c() {
    let nc = TempNc::new("not_hdf5");
    std::fs::write(&nc.0, b"neither HDF5 nor any other format").expect("write");
    assert!(!is_pure_only(&nc.0));
}

#[test]
fn a_netcdf_c_panic_becomes_an_error() {
    let _lock = netcdf_lock();
    let nc = TempNc::new("netcdf_c_panic");
    {
        let mut file = netcdf::create(&nc.0).expect("create");
        file.add_dimension("x", 3).expect("dim");
    }
    let result: Result<(), _> = with_netcdf_c(nc.path(), |_| panic!("Netcdf(-107)"));
    let message = result.map_err(|e| e.to_string());
    assert_eq!(
        message,
        Err("unreadable or unsupported data: Netcdf(-107)".to_owned())
    );
}

/// netCDF-C's attribute panic on a real file (the `netcdf` crate unwraps `NC_EATTMETA`)
/// is an error: `cargo test --lib netcdf_c_attribute -- --ignored`.
#[test]
#[ignore = "local files"]
fn a_netcdf_c_attribute_panic_on_a_dev_file_is_an_error() {
    let _lock = netcdf_lock();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../dev/test-data/hdf5-mat/gdal_attr_nd.h5"
    );
    let result = with_netcdf_c(path, |r| Ok(r.global_attributes().len()));
    let message = result.map_err(|e| e.to_string());
    assert_eq!(
        message,
        Err("unreadable or unsupported data: called `Result::unwrap()` on an `Err` value: Netcdf(-107)".to_owned())
    );
}

/// Every HDF5 and netCDF-4 file in the git-ignored `dev/test-data/hdf5-mat` opens, or fails
/// with an error, without a panic (`SOURCES.md` there lists them):
/// `cargo test --lib dev_hdf5_files -- --ignored --nocapture`.
#[test]
#[ignore = "local files"]
fn dev_hdf5_files_open_without_panicking() {
    let _lock = netcdf_lock();
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../dev/test-data/hdf5-mat");
    let mut entries: Vec<_> = (std::fs::read_dir(dir).expect("dir").flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "h5" || x == "nc"))
        .collect();
    entries.sort();
    let mut panicked = Vec::new();
    for path in &entries {
        let opened = std::panic::catch_unwind(|| {
            ArrayFileBlockStore::open_local(path.to_str().unwrap_or_default())
                .and_then(|s| Ok((s.pure_reader()?.is_some(), s.inspect()?.variables.len())))
        });
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        match opened {
            Ok(Ok((true, n))) => println!("hdf5-pure ok, {n} variables: {name}"),
            Ok(Ok((false, n))) => println!("netCDF-C  ok, {n} variables: {name}"),
            Ok(Err(e)) => println!("error: {name}: {e}"),
            Err(_) => panicked.push(name.to_owned()),
        }
    }
    assert_eq!(panicked, Vec::<String>::new());
}
