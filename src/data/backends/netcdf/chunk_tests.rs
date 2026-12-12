//! Chunked variables: every reader reports the stored chunk shape, and
//! `hdf5-pure` keeps a variable's chunk index and decoded chunks between reads.

use std::sync::Arc;

use super::test_support::{Counts, TempNc, inspect, netcdf_lock};
use crate::data::DatasetMetadata;
use crate::data::backends::array_file::open::open_source;
use crate::data::backends::range::{RangeError, RangeSource};
use crate::data::blocks::BlockStore;

/// The bytes of a file in memory, counting what is read of them.
struct Counted {
    bytes: Vec<u8>,
    read: Arc<Counts>,
}

impl RangeSource for Counted {
    fn len(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), RangeError> {
        let start = offset as usize;
        let part = (self.bytes.get(start..start + buf.len()))
            .ok_or_else(|| RangeError::new("past the end"))?;
        buf.copy_from_slice(part);
        self.read.add(buf.len() as u64);
        Ok(())
    }
}

/// `v(time=12, y=40, x=40)` in deflated `2 x 4 x 4` chunks: 600 of them, a
/// chunk index of several B-tree nodes.
fn small_chunks(nc: &TempNc) {
    let mut file = netcdf::create(&nc.0).expect("create");
    file.add_dimension("time", 12).expect("time");
    file.add_dimension("y", 40).expect("y");
    file.add_dimension("x", 40).expect("x");
    let mut var = (file.add_variable::<f32>("v", &["time", "y", "x"])).expect("v");
    var.set_compression(4, false).expect("deflate");
    var.set_chunking(&[2, 4, 4]).expect("chunks");
    let values: Vec<f32> = (0..12 * 40 * 40).map(|i| i as f32).collect();
    var.put_values(&values, ..).expect("values");
}

#[test]
fn a_read_again_reads_nothing_from_the_file() {
    let _lock = netcdf_lock();
    let nc = TempNc::new("chunk_index_kept");
    small_chunks(&nc);
    let read = Arc::new(Counts::default());
    let bytes = std::fs::read(&nc.0).expect("bytes");
    let source = Counted {
        bytes,
        read: read.clone(),
    };
    let reader = open_source(source, nc.path()).expect("open");
    let var = reader.variable("v").expect("v");
    let window = ([3, 0, 0], [1, 40, 40]);
    let first = reader.read(&var, &window.0, &window.1).expect("first");
    let after_first = read.bytes();
    let again = reader.read(&var, &window.0, &window.1).expect("again");
    assert_eq!(read.bytes(), after_first, "index and chunks kept");
    assert!(
        matches!((&first, &again), (crate::data::backends::array_file::reader::Raw::F32(a), crate::data::backends::array_file::reader::Raw::F32(b)) if a == b && a[0] == 3.0 * 1600.0)
    );
}

fn chunk_shape(meta: &DatasetMetadata, name: &str) -> Vec<u64> {
    let var = meta.variables.iter().find(|v| v.name == name);
    var.map(|v| v.chunk_shape.clone()).unwrap_or_default()
}

/// netCDF-4: chunked variables report their chunks, contiguous ones their
/// shape; both readers agree (`inspect` goes through `Parity`).
#[test]
fn netcdf4_variables_report_their_chunks() {
    let _lock = netcdf_lock();
    let nc = TempNc::new("chunk_shapes_nc4");
    let meta = inspect(&nc, |file| {
        file.add_unlimited_dimension("time").expect("time");
        file.add_dimension("y", 40).expect("y");
        file.add_dimension("x", 40).expect("x");
        let mut v = (file.add_variable::<f32>("v", &["time", "y", "x"])).expect("v");
        v.set_chunking(&[6, 8, 15]).expect("chunks");
        v.put_values(&vec![1.0f32; 12 * 1600], (0..12, .., ..))
            .expect("v values");
        let mut m = (file.add_variable::<f32>("mask", &["y", "x"])).expect("mask");
        m.put_values(&vec![0.0f32; 1600], ..).expect("mask values");
    });
    assert_eq!(chunk_shape(&meta, "v"), [6, 8, 15]);
    assert_eq!(chunk_shape(&meta, "mask"), [40, 40], "contiguous");
}

/// Classic files: a record variable is stored a record at a time, a fixed
/// one in one piece.
#[test]
fn classic_variables_report_records() {
    let _lock = netcdf_lock();
    let nc = TempNc::new("chunk_shapes_classic");
    {
        let options = netcdf::Options::_64BIT_OFFSET;
        let mut file = netcdf::create_with(&nc.0, options).expect("create");
        file.add_unlimited_dimension("time").expect("time");
        file.add_dimension("y", 4).expect("y");
        // Classic files define every variable before writing any.
        file.add_variable::<f32>("v", &["time", "y"]).expect("v");
        file.add_variable::<f32>("mask", &["y"]).expect("mask");
        file.enddef().expect("end of definitions");
        let mut v = file.variable_mut("v").expect("v");
        v.put_values(&[1.0f32; 12], (0..3, ..)).expect("v values");
        let mut m = file.variable_mut("mask").expect("mask");
        m.put_values(&[0.0f32; 4], ..).expect("mask values");
    }
    let meta = (super::test_support::Parity::open(nc.path()))
        .and_then(|p| p.inspect())
        .expect("inspect");
    assert_eq!(chunk_shape(&meta, "v"), [1, 4]);
    assert_eq!(chunk_shape(&meta, "mask"), [4]);
}
