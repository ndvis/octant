//! What the NetCDF backend reads of a file, whatever reads it: netCDF-C on the
//! desktop (`c_reader.rs`), `hdf5-pure` in the browser's data workers and for
//! MATLAB files (`pure/`). Inspection, coordinates, calibration, slicing and
//! orientation run once over it (`inspect.rs`, `coord_scan.rs`, `coords.rs`,
//! `slice.rs`), so a file shows the same on both.

use std::collections::HashMap;

use crate::data::DataCalibration;
use crate::data::blocks::BlockStoreError;

/// One variable as its reader describes it.
#[derive(Debug, Clone)]
pub struct NcVar {
    /// Its path from the root: `t`, or `group/t`.
    pub path: String,
    /// `float32`, `int16`, ..., `char` (`NC_CHAR`), `string`, or the kind of an
    /// unplottable type (`compound`, `opaque`, `enum`, `vlen`).
    pub data_type: &'static str,
    /// Each dimension's name and length, in storage order.
    pub dims: Vec<(String, usize)>,
    /// Its attributes as text, bookkeeping ones left out; shared by its blocks.
    pub attributes: std::sync::Arc<HashMap<String, String>>,
    /// CF scale, offset and masking, from its numeric attributes.
    pub calibration: DataCalibration,
    /// How it is stored: one chunk's length along each dimension (a classic record
    /// variable's record counts as one), `None` when stored as one piece.
    pub chunks: Option<Vec<usize>>,
}

impl NcVar {
    /// Its name within its group.
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn shape(&self) -> impl Iterator<Item = usize> + '_ {
        self.dims.iter().map(|(_, len)| *len)
    }

    /// Its stored chunk's shape: [`chunks`](Self::chunks), else the whole variable.
    pub fn chunk_shape(&self) -> Vec<u64> {
        match &self.chunks {
            Some(chunks) => chunks.iter().map(|&n| n as u64).collect(),
            None => self.shape().map(|n| n as u64).collect(),
        }
    }
}

/// The chunks of a variable of `dims` stored a slice at a time: one index along each of its
/// first `leading` dimensions, the rest whole (a classic record variable's record: 1; a GRIB
/// message: all but its grid's two).
pub fn slice_chunks(dims: &[(String, usize)], leading: usize) -> Vec<usize> {
    (dims.iter().enumerate())
        .map(|(i, (_, len))| if i < leading { 1 } else { *len })
        .collect()
}

/// Values as read: `float32` variables as `f32`, every other number as `f64`.
pub enum Raw {
    F32(Vec<f32>),
    F64(Vec<f64>),
}

pub trait NcReader {
    /// The root group's attributes.
    fn global_attributes(&self) -> HashMap<String, String>;
    /// Every variable: the root's, then each group's followed by its subgroups'.
    fn variables(&self) -> Vec<NcVar>;
    /// The variable at `path`, or `None`.
    fn variable(&self, path: &str) -> Option<NcVar>;
    /// The window `start..start + count` of numeric `var`, uncalibrated.
    fn read(&self, var: &NcVar, start: &[usize], count: &[usize]) -> Result<Raw, BlockStoreError>;
    /// The labels of a text variable `coord_read::text_dimension` accepts.
    fn labels(&self, var: &NcVar) -> Option<Vec<String>>;
}

/// `what` failed with `e`.
pub fn failed(what: &str, e: impl std::fmt::Display) -> BlockStoreError {
    format!("{what}: {e}").into()
}

/// One value alone, several as `[a, b]`, as netCDF-C prints attributes.
pub fn list<T: std::fmt::Display + std::fmt::Debug>(values: &[T]) -> String {
    match values {
        [one] => one.to_string(),
        _ => format!("{values:?}"),
    }
}

/// `name` within the group at `prefix` (`""` the root).
pub fn join(prefix: &str, name: &str) -> String {
    match prefix {
        "" => name.to_owned(),
        _ => format!("{prefix}/{name}"),
    }
}
