//! `octant-serve`: datasets on a remote host, served read-only by byte range
//! over HTTP for Octant on the user's machine (through `ssh -L`). Mirrors the
//! VS Code extension's server (`editors/vscode/src/server.ts`): everything
//! under a random `/t/<token>/` prefix, ranges, CORS, and `?octant=list` on a
//! folder answering its entries, which Octant walks to build the
//! consolidated metadata unconsolidated Zarr lacks.

pub mod adopt;
mod app;
pub mod args;
mod mount;
mod range;

pub use app::root as web_root;
pub use mount::Mount;
use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};
use range::Range;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use tiny_http::{Header, Method, Request, Response, StatusCode};

pub(crate) type Reply = Response<Box<dyn Read + Send>>;

/// The deployed web app.
pub const WEB_APP: &str = "https://ndvis.github.io/octant/";

/// Characters escaped in a link's `src` (`+` too: a query reads it as a space).
const QUERY: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'&')
    .add(b'+')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'`');

/// The link to the web app at `app` opening `target` (an address on this
/// machine, so it works in a browser where the port is forwarded to the same
/// number).
pub fn web_link(app: &str, target: &str) -> String {
    format!("{app}?src={}", utf8_percent_encode(target, QUERY))
}

/// A token given on the first line of `input` (`--token-stdin`): 16 to 128
/// letters or digits, so it is safe in a URL path.
pub fn read_token(mut input: impl io::BufRead) -> Result<String, String> {
    let mut line = String::new();
    input
        .read_line(&mut line)
        .map_err(|e| format!("cannot read the token: {e}"))?;
    let token = line.trim();
    let fits =
        (16..=128).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_alphanumeric());
    if fits {
        Ok(token.to_owned())
    } else {
        Err(
            "--token-stdin: the first input line is not a token (16 to 128 letters or digits)"
                .into(),
        )
    }
}

/// Answers `request` from `mount`.
pub fn handle(request: Request, mount: &Mount) {
    let range = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Range"))
        .map(|h| h.value.as_str().to_owned());
    let reply = respond(request.method(), request.url(), range.as_deref(), mount);
    // A client that went away is no error of ours.
    let _ = request.respond(reply);
}

fn respond(method: &Method, url: &str, range: Option<&str>, mount: &Mount) -> Reply {
    match method {
        Method::Options => {
            return empty(204)
                .header("Access-Control-Allow-Methods", "GET, HEAD, OPTIONS")
                .header("Access-Control-Allow-Headers", "Range")
                // Chrome asks before a public page (the deployed web app)
                // reads from this machine's addresses.
                .header("Access-Control-Allow-Private-Network", "true");
        }
        Method::Get | Method::Head => {}
        _ => return empty(405),
    }
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let Some(rest) = path.strip_prefix(&format!("/t/{}/", mount.token)) else {
        return empty(404);
    };
    let Ok(rest) = percent_decode_str(rest).decode_utf8() else {
        return empty(400);
    };
    match rest.split_once('/') {
        Some(("fs", rest)) => data(mount, rest, query, range),
        Some(("app", rest)) => match &mount.web {
            Some(web) => app::file(web, rest, range),
            None => empty(404),
        },
        _ => empty(404),
    }
}

/// A file of the served folder, or (`?octant=list`) a folder's entries.
fn data(mount: &Mount, rest: &str, query: &str, range: Option<&str>) -> Reply {
    let (name, rel) = rest.split_once('/').unwrap_or((rest, ""));
    if name != mount.name {
        return empty(404);
    }
    match mount.resolve(rel) {
        Err(code) => empty(code),
        Ok(file) if query.split('&').any(|q| q == "octant=list") => listing(&file, mount),
        // The data may change while it is served: never cached.
        Ok(file) => send_file(&file, range, "application/octet-stream", "no-store")
            .unwrap_or_else(|_| empty(404)),
    }
}

/// The file at `path`, or the part of it `range` asks for.
pub(crate) fn send_file(
    path: &Path,
    range: Option<&str>,
    content_type: &str,
    cache: &str,
) -> io::Result<Reply> {
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Ok(empty(404));
    }
    let size = meta.len();
    let (status, start, len) = match range::parse(range, size) {
        Range::Whole => (200, 0, size),
        Range::Part(start, end) => (206, start, end - start + 1),
        Range::Unsatisfiable => {
            return Ok(empty(416).header("Content-Range", &format!("bytes */{size}")));
        }
    };
    file.seek(SeekFrom::Start(start))?;
    let mut reply = reply(status, file.take(len), len as usize)
        .header("Accept-Ranges", "bytes")
        .header("Content-Type", content_type)
        .header("Cache-Control", cache);
    if status == 206 {
        let end = start + len - 1;
        reply = reply.header("Content-Range", &format!("bytes {start}-{end}/{size}"));
    }
    Ok(reply)
}

/// The entries of the folder at `path` as JSON: `[{ name, is_dir, size }]`.
/// Broken symlinks, and symlinks leaving `mount.root` when `!mount.follow_symlinks`,
/// are omitted.
fn listing(path: &Path, mount: &Mount) -> Reply {
    let entries = match std::fs::read_dir(path) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotADirectory => return empty(400),
        Err(_) => return empty(404),
    };
    let list: Vec<serde_json::Value> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let entry_path = entry.path();
            let stat_path = if mount.follow_symlinks {
                entry_path
            } else {
                let canonical = entry_path.canonicalize().ok()?;
                if !canonical.starts_with(&mount.root) {
                    return None;
                }
                canonical
            };
            let meta = std::fs::metadata(&stat_path).ok()?;
            let size = if meta.is_file() { meta.len() } else { 0 };
            let name = entry.file_name().to_string_lossy().into_owned();
            Some(serde_json::json!({ "name": name, "is_dir": meta.is_dir(), "size": size }))
        })
        .collect();
    let body = serde_json::Value::Array(list).to_string().into_bytes();
    let len = body.len();
    reply(200, io::Cursor::new(body), len)
        .header("Content-Type", "application/json")
        .header("Cache-Control", "no-store")
}

pub(crate) fn empty(status: u16) -> Reply {
    reply(status, io::empty(), 0).header("Cache-Control", "no-store")
}

/// A reply of `len` bytes from `body`, for a browser page too (CORS).
fn reply(status: u16, body: impl Read + Send + 'static, len: usize) -> Reply {
    let body: Box<dyn Read + Send> = Box::new(body);
    Response::new(StatusCode(status), Vec::new(), body, Some(len), None)
        // tiny_http sends bodies of 32 KiB and more chunked, without the
        // `Content-Length` a browser reads a file's size from (`HEAD`).
        .with_chunked_threshold(usize::MAX)
        .header("Access-Control-Allow-Origin", "*")
        .header(
            "Access-Control-Expose-Headers",
            "Content-Length, Content-Range, Accept-Ranges",
        )
}

trait WithHeader {
    fn header(self, name: &str, value: &str) -> Self;
}

impl WithHeader for Reply {
    /// The reply with header `name: value` (left out if not valid ASCII,
    /// which ours always are).
    fn header(self, name: &str, value: &str) -> Self {
        match Header::from_bytes(name.as_bytes(), value.as_bytes()) {
            Ok(h) => self.with_header(h),
            Err(()) => self,
        }
    }
}
