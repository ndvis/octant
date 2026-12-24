//! A combined variable read through `BlockLoader`, over a store of small grids.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::{BlockLoader, BlockRequest, BlockStore, BlockStoreError};
use crate::octant_block::OctantBlock;
use crate::slice_request::{DimensionSelection as S, SliceRequest};
use crate::{DataSource, Format, StoreHandle};

/// `a`, `b` and `c` of `[time, x]` filled with their number, `flipped` turned along x, and
/// `short` of one x; `moved` lies at another x, `nan` and `nan2` at a missing one. What was
/// read is kept.
#[derive(Default)]
struct Grids(Arc<Mutex<Vec<String>>>);

impl BlockStore for Grids {
    fn backend_name(&self) -> &str {
        "grids"
    }
    fn variables(&self) -> Result<Vec<String>, BlockStoreError> {
        Ok(Vec::new())
    }
    fn fetch_block(&self, r: &SliceRequest) -> Result<OctantBlock, BlockStoreError> {
        self.0.lock().expect("reads").push(r.variable.clone());
        let nx = if r.variable == "short" { 1 } else { 2 };
        let (origin, shape) = r.window(&[5, nx])?;
        let value = f32::from(r.variable.as_bytes()[0] - b'a');
        let mut block = OctantBlock::new(
            r.variable.clone(),
            shape.clone(),
            vec!["time".into(), "x".into()],
            origin,
            vec![value; shape.iter().product()],
            HashMap::new(),
            HashMap::new(),
        )?;
        let x = match r.variable.as_str() {
            "moved" => vec![5.0, 6.0],
            "nan" | "nan2" => vec![0.0, f64::NAN],
            _ => vec![0.0, 1.0],
        };
        if r.variable != "short" {
            block.coordinates.insert("x".into(), x);
        }
        if r.variable == "flipped" {
            block.flipped_dims.push("x".into());
        }
        Ok(block)
    }
}

/// The block of `name` at time 3 over `bands`, and what the store read.
fn load(name: &str, bands: S) -> (Result<OctantBlock, String>, Vec<String>) {
    let store = Grids::default();
    let reads = store.0.clone();
    let source = DataSource::new("grids", Format::Zarr, "/grids.zarr", "grids");
    let handle = StoreHandle::new(source, Arc::new(store));
    let slice = SliceRequest::new(name, vec![bands, S::index(3), S::range(0, 2)]);
    let block = BlockLoader::load_one(&BlockRequest::new(handle, slice));
    let mut reads = reads.lock().expect("reads").clone();
    // Parts are read at the same time, in any order.
    reads.sort();
    (block.map_err(|e| e.to_string()), reads)
}

#[test]
fn parts_are_stacked_along_the_band() {
    let (block, reads) = load("rgb(c,a,b)", S::range(0, 3));
    let block = block.expect("a block");
    assert_eq!(block.variable_name, "rgb(c,a,b)");
    assert_eq!(block.dimension_names, ["band", "time", "x"]);
    assert_eq!(
        (&block.shape[..], &block.origin[..]),
        (&[3, 1, 2][..], &[0, 3, 0][..])
    );
    assert_eq!(block.values[..], [2.0, 2.0, 0.0, 0.0, 1.0, 1.0]);
    assert_eq!(reads, ["a", "b", "c"]);
}

#[test]
fn only_the_bands_selected_are_read_and_a_repeated_one_once() {
    let (block, reads) = load("rgb(c,a,a)", S::range(1, 3));
    let block = block.expect("a block");
    assert_eq!((&block.shape[..], block.origin[0]), (&[2, 1, 2][..], 1));
    assert_eq!(block.values[..], [0.0; 4]);
    assert_eq!(reads, ["a"]);

    let (block, reads) = load("rgb(c,a,b)", S::index(2));
    assert_eq!(block.expect("a block").origin, [2, 3, 0]);
    assert_eq!(reads, ["b"]);
}

#[test]
fn parts_laid_out_differently_are_refused() {
    for other in ["short", "flipped", "moved"] {
        let (block, _) = load(&format!("rgb(a,b,{other})"), S::range(0, 3));
        let error = format!("'a' and '{other}' are not on the same grid");
        assert_eq!(block.err(), Some(error));
    }
}

#[test]
fn parts_missing_the_same_coordinate_are_stacked() {
    let (block, _) = load("rgb(nan,nan2,nan)", S::range(0, 3));
    assert_eq!(block.map(|b| b.shape), Ok(vec![3, 1, 2]));
}

/// `Grids`, keeping the name of the thread each read ran on.
struct Threads(Grids, Arc<Mutex<Vec<String>>>);

impl BlockStore for Threads {
    fn backend_name(&self) -> &str {
        "threads"
    }
    fn variables(&self) -> Result<Vec<String>, BlockStoreError> {
        Ok(Vec::new())
    }
    fn fetch_block(&self, r: &SliceRequest) -> Result<OctantBlock, BlockStoreError> {
        let name = std::thread::current().name().unwrap_or("").to_string();
        self.1.lock().expect("threads").push(name);
        self.0.fetch_block(r)
    }
}

#[test]
fn parts_are_read_on_the_background_pool() {
    let threads = Arc::<Mutex<Vec<String>>>::default();
    let store = Threads(Grids::default(), threads.clone());
    let source = DataSource::new("threads", Format::Zarr, "/threads.zarr", "threads");
    let handle = StoreHandle::new(source, Arc::new(store));
    let slice = SliceRequest::new(
        "rgb(a,b,c)",
        vec![S::range(0, 3), S::index(3), S::range(0, 2)],
    );
    let request = BlockRequest::new(handle, slice);
    let (tx, rx) = std::sync::mpsc::channel();
    crate::utils::executor::TaskExecutor::spawn_background(move || {
        let block = BlockLoader::load_one(&request);
        tx.send(block.map(|b| b.shape).map_err(|e| e.to_string()))
            .ok();
    });
    let shape = rx.recv().expect("the load ended");
    assert_eq!(shape, Ok(vec![3, 1, 2]));
    let threads = threads.lock().expect("threads");
    assert_eq!(threads.len(), 3);
    assert!(
        threads.iter().all(|t| t.starts_with("octant-bg-")),
        "{threads:?}"
    );
}
