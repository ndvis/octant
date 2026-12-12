//! Desktop remote HTTP [`RangeSource`]: ranged `reqwest` calls on the shared Tokio
//! runtime behind a [`ReadAhead`] cache.

use crate::data::blocks::BlockStoreError;

use super::{RangeError, RangeSource, ReadAhead};

/// Opens the remote file at `url` for synchronous ranged reads on the shared Tokio runtime.
/// Must be called from a worker/background thread, never from the Tokio runtime itself.
pub fn open_http(url: &str) -> Result<impl RangeSource + Send + Sync + 'static, BlockStoreError> {
    let runtime = crate::utils::executor::get_shared_tokio_rt();
    let len = runtime.block_on(crate::data::backends::http::fetch_url_size(url))?;
    let url = url.to_owned();
    Ok(ReadAhead::new(len, move |offset, length| {
        let read = crate::data::backends::http::fetch_url_byte_range(&url, offset, length);
        runtime.block_on(read).map_err(RangeError::new)
    }))
}
