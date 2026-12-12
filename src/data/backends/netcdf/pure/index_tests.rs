//! Which datasets keep a parsed chunk index: those a version 1 B-tree indexes descend it per
//! read instead (`windowed`), every other kind keeps the file's index cache.

use hdf5_pure::{ChunkIndex, FileBuilder};

use super::PureReader;
use crate::data::backends::netcdf::test_support::{TempNc, netcdf_lock};
use crate::data::backends::range::ReadAhead;

/// The open file's dataset holding `path`.
fn dataset<'a>(reader: &'a PureReader, path: &str) -> &'a hdf5_pure::Dataset {
    let entry = reader.entries.iter().find(|e| e.var.path == path);
    &entry.unwrap_or_else(|| panic!("{path}")).dataset
}

/// `bytes` read through a [`ReadAhead`], as a remote file is.
fn open(bytes: Vec<u8>) -> PureReader {
    let len = bytes.len() as u64;
    let source = ReadAhead::new(len, move |o, n| {
        Ok(bytes[o as usize..(o + n) as usize].to_vec())
    });
    PureReader::open(source, "test").expect("open")
}

#[test]
fn a_version_1_b_tree_is_descended_per_read() {
    let _lock = netcdf_lock();
    let nc = TempNc::new("index_v1");
    {
        let mut file = netcdf::create(&nc.0).expect("create");
        file.add_dimension("y", 8).expect("y");
        file.add_dimension("x", 8).expect("x");
        let mut v = (file.add_variable::<f32>("v", &["y", "x"])).expect("v");
        v.set_chunking(&[2, 2]).expect("chunks");
        v.put_values(&[1.0f32; 64], ..).expect("values");
    }
    let reader = open(std::fs::read(&nc.0).expect("bytes"));
    let v = dataset(&reader, "v");
    assert!(matches!(v.chunk_index(), Ok(Some(ChunkIndex::BTreeV1))));
    assert!(!v.chunk_cache_config().index_cache_enabled());
}

#[test]
fn other_chunk_indexes_keep_theirs() {
    let values: Vec<f32> = (0..48).map(|i| i as f32).collect();
    let mut builder = FileBuilder::new();
    (builder.create_dataset("v"))
        .with_f32_data(&values)
        .with_shape(&[6, 8])
        .with_chunks(&[2, 4]);
    let reader = open(builder.finish().expect("file"));
    let v = dataset(&reader, "v");
    assert!(!matches!(v.chunk_index(), Ok(Some(ChunkIndex::BTreeV1))));
    assert!(v.chunk_cache_config().index_cache_enabled());
    let var = crate::data::backends::array_file::reader::ArrayFileReader::variable(&reader, "v")
        .expect("v");
    let read = crate::data::backends::array_file::reader::ArrayFileReader::read(
        &reader,
        &var,
        &[2, 4],
        &[2, 4],
    )
    .expect("read");
    let super::Raw::F32(read) = read else {
        panic!("float32 values");
    };
    assert_eq!(read, [20.0, 21.0, 22.0, 23.0, 28.0, 29.0, 30.0, 31.0]);
}
