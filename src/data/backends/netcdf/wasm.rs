//! The browser's NetCDF store. `hdf5-pure` reads synchronously, which only a Web Worker
//! can: a data worker opens the file (`open`, from `data::worker::host`) and keeps it
//! until its dataset closes (`release`); the page asks a worker for the inspection
//! (`data::worker::inspect`) and for blocks. On the page the store reads nothing.

use std::cell::RefCell;
use std::collections::HashMap;

use super::open::{Shared, open_source};
use super::reader::NcReader;
use crate::data::DataSource;
use crate::data::blocks::BlockStoreError;

thread_local! {
    /// The files open in this worker, by URL.
    /// Held as `dyn NcReader` so that only the worker's `open` names the readers, which
    /// keeps `hdf5-pure` out of the page's `.wasm`.
    static OPEN: RefCell<HashMap<String, Shared>> = RefCell::default();
}

#[derive(Debug, Clone)]
pub struct NetCdfBlockStore {
    uri: String,
}

impl NetCdfBlockStore {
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
        f: impl FnOnce(&dyn NcReader) -> Result<R, BlockStoreError>,
    ) -> Result<R, BlockStoreError> {
        let reader = OPEN.with_borrow(|o| o.get(&self.uri).cloned());
        match reader {
            Some(reader) => f(reader.as_ref()),
            None => Err("NetCDF files are read by the data workers, which are not running".into()),
        }
    }
}

/// Opens `source` in this worker, once (`data::worker::host`).
pub async fn open(source: &DataSource) -> Result<(), String> {
    let uri = source.uri.trim_end_matches('/').to_owned();
    if OPEN.with_borrow(|o| o.contains_key(&uri)) {
        return Ok(());
    }
    let source = crate::data::backends::worker_reads::open(&uri).await?;
    let reader = open_source(source, &uri).map_err(|e| {
        crate::data::backends::worker_reads::release(&uri);
        e.to_string()
    })?;
    OPEN.with_borrow_mut(|o| o.insert(uri, reader));
    Ok(())
}

/// Lets go of the file at `uri`.
pub fn release(uri: &str) {
    let uri = uri.trim_end_matches('/');
    OPEN.with_borrow_mut(|o| o.remove(uri));
    crate::data::backends::worker_reads::release(uri);
}
