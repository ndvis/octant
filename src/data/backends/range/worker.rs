//! Browser data-worker [`RangeSource`]: a local `File` handed over by the page, read
//! through `FileReaderSync`, or a remote URL read by synchronous ranged `XmlHttpRequest`
//! (with GCS CORS fallback). Both sit behind [`ReadAhead`], matching the desktop.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use super::{RangeError, ReadAhead};
use crate::data::backends::http::gcs;

/// Reads `length` bytes at `offset`.
type Fetch = Box<dyn Fn(u64, u64) -> Result<Vec<u8>, RangeError> + Send + Sync>;

/// A worker store's ranged byte source.
pub type WorkerSource = ReadAhead<Fetch>;

/// Milliseconds a stalled server may hold the worker, as `http::fetch` gives up.
const TIMEOUT_MS: u32 = 60_000;

thread_local! {
    /// Local files owned by active `LocalFileGuard`s in this single-threaded worker.
    static FILES: RefCell<HashMap<u64, web_sys::File>> = RefCell::default();
    static NEXT_FILE_ID: Cell<u64> = const { Cell::new(0) };
}

/// Owns a local `web_sys::File` entry in `FILES` and removes it automatically on drop.
struct LocalFileGuard(u64);

impl LocalFileGuard {
    fn insert(file: web_sys::File) -> Self {
        let id = NEXT_FILE_ID.with(|n| {
            let id = n.get();
            n.set(id.wrapping_add(1));
            id
        });
        FILES.with_borrow_mut(|f| f.insert(id, file));
        Self(id)
    }
}

impl Drop for LocalFileGuard {
    fn drop(&mut self) {
        FILES
            .try_with(|f| {
                if let Ok(mut map) = f.try_borrow_mut() {
                    map.remove(&self.0);
                }
            })
            .ok();
    }
}

/// Opens the file at `uri` (no trailing slash): `local://` from the page, else over HTTP
/// (`s3://` and `gs://` through their HTTPS hosts).
pub async fn open_worker(uri: &str) -> Result<WorkerSource, String> {
    if uri.starts_with(crate::data::backends::local::SCHEME) {
        let file = crate::data::worker::file_from_page(uri).await?;
        let len = file.size() as u64;
        let guard = LocalFileGuard::insert(file);
        let label = uri.to_owned();
        // Pass `&guard` (not `guard.0`, which is `Copy`) so the `move` closure owns `guard`
        // and keeps the file in `FILES` until `ReadAhead` is dropped.
        let fetch: Fetch = Box::new(move |o, n| read_local(&guard, &label, o, n));
        return Ok(ReadAhead::new(len, fetch));
    }
    let url = crate::utils::remote::s3_to_https(uri);
    let len = crate::data::backends::http::fetch_url_size(&url).await?;
    let fetch: Fetch = Box::new(move |o, n| read_http(&url, len, o, n));
    Ok(ReadAhead::new(len, fetch))
}

fn source_error(what: &str, e: impl std::fmt::Debug) -> RangeError {
    RangeError::new(format!("{what}: {e:?}"))
}

/// A zeroed buffer of `length` bytes, refused when it cannot be one on this target.
fn buffer(what: &str, length: u64) -> Result<Vec<u8>, RangeError> {
    let n = usize::try_from(length).map_err(|_| source_error(what, "length overflow"))?;
    Ok(vec![0; n])
}

/// `length` bytes at `offset` of the local file owned by `guard`.
fn read_local(
    guard: &LocalFileGuard,
    label: &str,
    offset: u64,
    length: u64,
) -> Result<Vec<u8>, RangeError> {
    let mut buf = buffer(label, length)?;
    let end = offset.saturating_add(length);
    let slice = FILES.with_borrow(|f| {
        let file = f
            .get(&guard.0)
            .ok_or_else(|| source_error(label, "released"))?;
        file.slice_with_f64_and_f64(offset as f64, end as f64)
            .map_err(|e| source_error(label, e))
    })?;
    let reader = web_sys::FileReaderSync::new().map_err(|e| source_error(label, e))?;
    let bytes = reader
        .read_as_array_buffer(&slice)
        .map_err(|e| source_error(label, e))?;
    copy(&js_sys::Uint8Array::new(&bytes), &mut buf, label)?;
    Ok(buf)
}

/// `length` bytes at `offset` of the remote file at `url`, `len` bytes long, by a
/// synchronous ranged request (the server must allow `Range`). Uses `gcs::known` so
/// buckets whose CORS block was already detected during `fetch_url_size` go straight
/// to GCS's JSON media endpoint without retrying on timeout.
fn read_http(url: &str, len: u64, offset: u64, length: u64) -> Result<Vec<u8>, RangeError> {
    let url = gcs::known(url);
    let url = url.as_ref();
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

fn copy(bytes: &js_sys::Uint8Array, buf: &mut [u8], what: &str) -> Result<(), RangeError> {
    if bytes.length() as usize != buf.len() {
        return Err(source_error(what, "short read"));
    }
    bytes.copy_to(buf);
    Ok(())
}
