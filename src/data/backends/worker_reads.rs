//! How a data worker's synchronous stores (NetCDF, LAS) read their file: a local file the page
//! handed over, by `FileReaderSync`; a remote one by synchronous ranged requests. Both behind
//! `ReadAhead`, as the desktop reads.

use std::cell::RefCell;
use std::collections::HashMap;

use hdf5_pure::FormatError;

use super::netcdf::pure::read_ahead::ReadAhead;

/// Reads `length` bytes at `offset`.
type Fetch = Box<dyn Fn(u64, u64) -> Result<Vec<u8>, FormatError> + Send + Sync>;

/// A worker store's file.
pub type WorkerSource = ReadAhead<Fetch>;

/// Milliseconds a stalled server may hold the worker, as `http::fetch` gives up.
const TIMEOUT_MS: u32 = 60_000;

thread_local! {
    /// Local files the page handed over, by URL, read by `read_local`.
    static FILES: RefCell<HashMap<String, web_sys::File>> = RefCell::default();
}

/// The file at `uri` (no trailing slash): `local://` from the page, else over HTTP (`s3://`
/// through the bucket's https host).
pub async fn open(uri: &str) -> Result<WorkerSource, String> {
    if uri.starts_with(super::local::SCHEME) {
        let file = crate::data::worker::file_from_page(uri).await?;
        let len = file.size() as u64;
        FILES.with_borrow_mut(|f| f.insert(uri.to_owned(), file));
        let local = uri.to_owned();
        return Ok(ReadAhead::new(
            len,
            Box::new(move |o, n| read_local(&local, o, n)),
        ));
    }
    let url = crate::utils::remote::s3_to_https(uri);
    let len = super::http::fetch_url_size(&url).await?;
    let fetch: Fetch = Box::new(move |o, n| read_http(&url, len, o, n));
    Ok(ReadAhead::new(len, fetch))
}

/// Lets go of the local file at `uri`.
pub fn release(uri: &str) {
    FILES.with_borrow_mut(|f| f.remove(uri));
}

fn source_error(what: &str, e: impl std::fmt::Debug) -> FormatError {
    FormatError::Source(format!("{what}: {e:?}"))
}

/// A zeroed buffer of `length` bytes, refused when it cannot be one on this target.
fn buffer(what: &str, length: u64) -> Result<Vec<u8>, FormatError> {
    let n = usize::try_from(length).map_err(|_| source_error(what, "length overflow"))?;
    Ok(vec![0; n])
}

/// `length` bytes at `offset` of the local file at `uri`.
fn read_local(uri: &str, offset: u64, length: u64) -> Result<Vec<u8>, FormatError> {
    let mut buf = buffer(uri, length)?;
    let end = offset.saturating_add(length);
    let slice = FILES.with_borrow(|f| {
        let file = f.get(uri).ok_or_else(|| source_error(uri, "released"))?;
        (file.slice_with_f64_and_f64(offset as f64, end as f64)).map_err(|e| source_error(uri, e))
    })?;
    let reader = web_sys::FileReaderSync::new().map_err(|e| source_error(uri, e))?;
    let bytes = (reader.read_as_array_buffer(&slice)).map_err(|e| source_error(uri, e))?;
    copy(&js_sys::Uint8Array::new(&bytes), &mut buf, uri)?;
    Ok(buf)
}

/// `length` bytes at `offset` of the remote file at `url`, `len` bytes long, by a
/// synchronous ranged request (the server must allow `Range`).
fn read_http(url: &str, len: u64, offset: u64, length: u64) -> Result<Vec<u8>, FormatError> {
    let mut buf = buffer(url, length)?;
    if buf.is_empty() {
        return Ok(buf);
    }
    let last = offset.saturating_add(length - 1);
    let fail = |e: wasm_bindgen::JsValue| source_error(url, e);
    let xhr = web_sys::XmlHttpRequest::new().map_err(fail)?;
    xhr.open_with_async("GET", url, false).map_err(fail)?;
    xhr.set_request_header("Range", &format!("bytes={offset}-{last}"))
        .map_err(fail)?;
    xhr.set_response_type(web_sys::XmlHttpRequestResponseType::Arraybuffer);
    xhr.set_timeout(TIMEOUT_MS);
    xhr.send().map_err(fail)?;
    let bytes = js_sys::Uint8Array::new(&xhr.response().map_err(fail)?);
    match xhr.status().map_err(fail)? {
        206 => copy(&bytes, &mut buf, url)?,
        // The whole file asked for. Otherwise a server ignoring `Range` would send the
        // whole file for every read, and its start in place of the bytes asked for.
        200 if offset == 0 && length == len => copy(&bytes, &mut buf, url)?,
        200 => {
            let why = "the server does not support range requests";
            return Err(source_error(url, why));
        }
        status => return Err(source_error(url, format!("HTTP {status}"))),
    }
    Ok(buf)
}

fn copy(bytes: &js_sys::Uint8Array, buf: &mut [u8], what: &str) -> Result<(), FormatError> {
    if bytes.length() as usize != buf.len() {
        return Err(source_error(what, "short read"));
    }
    bytes.copy_to(buf);
    Ok(())
}
