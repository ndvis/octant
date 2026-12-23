//! `ChunkLimit`: an open file's datasets keep a bounded amount of decoded chunks together.

use hdf5_pure::FileBuilder;

use super::PureReader;
use super::handles::ChunkLimit;
use crate::backends::array_file::reader::{ArrayFileReader, Raw};
use crate::backends::las::test_files::MemSource;

/// One variable's values, in two chunks.
const VALUES: usize = 1024;
const BYTES: usize = VALUES * size_of::<f32>();

/// A file of the chunked variables `v0`, `v1`, ..., each holding its own number.
fn chunked(variables: usize) -> PureReader {
    let mut file = FileBuilder::new();
    for i in 0..variables {
        (file.create_dataset(&format!("v{i}")))
            .with_data(&[i as f32; VALUES])
            .with_shape(&[VALUES as u64])
            .with_chunks(&[VALUES as u64 / 2]);
    }
    PureReader::open(MemSource(file.finish().expect("finish")), "test").expect("open")
}

/// The bytes of decoded chunks each variable keeps.
fn kept(reader: &PureReader) -> Vec<usize> {
    let entries = reader.catalog.entries.iter();
    entries
        .map(|e| e.dataset().chunk_cache_stats().cached_bytes())
        .collect()
}

fn read(reader: &PureReader, path: &str) -> Vec<f32> {
    let var = reader.variable(path).expect("variable");
    match reader.read(&var, &[0], &[VALUES]).expect("read") {
        Raw::F32(values) => values,
        Raw::F64(_) => panic!("float32 values"),
    }
}

#[test]
fn chunks_read_longest_ago_are_dropped_over_the_limit() {
    let mut reader = chunked(3);
    reader.chunk_limit = ChunkLimit::new(2 * BYTES);
    read(&reader, "v0");
    read(&reader, "v1");
    assert_eq!(kept(&reader), [BYTES, BYTES, 0]);
    read(&reader, "v0");
    read(&reader, "v2");
    assert_eq!(kept(&reader), [BYTES, 0, BYTES]);
    assert_eq!(read(&reader, "v1"), [1.0; VALUES]);
    assert_eq!(kept(&reader), [0, BYTES, BYTES]);
}

#[test]
fn the_variable_just_read_keeps_its_chunks() {
    let mut reader = chunked(2);
    reader.chunk_limit = ChunkLimit::new(1);
    read(&reader, "v0");
    read(&reader, "v1");
    assert_eq!(kept(&reader), [0, BYTES]);
}
