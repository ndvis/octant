//! The browser's single-file array store (NetCDF, HDF5, MATLAB v7.3, GRIB2).
//! Its readers read synchronously, which only a Web Worker can: a data worker opens the
//! file (`open`, from `data::worker::host`) and keeps it until its dataset closes
//! (`release`); the page asks a worker for the inspection (`data::worker::inspect`) and
//! for blocks. On the page the store reads nothing.

use std::cell::RefCell;
use std::collections::HashMap;

use super::open::{Shared, open_source};
use super::reader::ArrayFileReader;
use crate::data::DataSource;
use crate::data::blocks::BlockStoreError;

thread_local! {
    /// The files open in this worker, by URL.
    /// Held as `dyn ArrayFileReader` so that only the worker's `open` names the readers,
    /// keeping `hdf5-pure` and `gribberish` out of the page's `.wasm`.
    static OPEN: RefCell<HashMap<String, Shared>> = RefCell::default();
}

#[derive(Debug, Clone)]
pub struct ArrayFileBlockStore {
    uri: String,
}

impl ArrayFileBlockStore {
    pub fn open_local(uri: &str) -> Result<Self, BlockStoreError> {
        Ok(Self {
            uri: uri.trim_end_matches('/').to_owned(),
        })
    }

    pub fn file_path(&self) -> &str {
        &self.uri
    }

    /// Runs `f` on the file this worker opened.
    pub(super) fn with_reader<R>(
        &self,
        f: impl FnOnce(&dyn ArrayFileReader) -> Result<R, BlockStoreError>,
    ) -> Result<R, BlockStoreError> {
        let reader = OPEN.with_borrow(|o| o.get(&self.uri).cloned());
        match reader {
            Some(reader) => f(reader.as_ref()),
            None => {
                Err("This file format is read by the data workers, which are not running".into())
            }
        }
    }
}

/// Opens `source` in this worker, once (`data::worker::host`).
pub async fn open(source: &DataSource) -> Result<(), String> {
    let uri = source.uri.trim_end_matches('/').to_owned();
    if OPEN.with_borrow(|o| o.contains_key(&uri)) {
        return Ok(());
    }
    let source = crate::data::backends::range::open_worker(&uri).await?;
    let reader = open_source(source, &uri).map_err(|e| e.to_string())?;
    OPEN.with_borrow_mut(|o| o.insert(uri, reader));
    Ok(())
}

/// Lets go of the file at `uri`.
pub fn release(uri: &str) {
    let uri = uri.trim_end_matches('/');
    OPEN.with_borrow_mut(|o| o.remove(uri));
}
