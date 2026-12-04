//! Octant's web app (`--web-dir`), served beside the data under
//! `/t/<token>/app/`: the page and the data then share one origin, so no
//! `https` page reads a local `http` address (which Safari blocks).

use crate::mount::within;
use crate::{Reply, empty, send_file};
use std::path::{Path, PathBuf};

/// Files do not change while one run serves them, and the token keeps their
/// URLs to this run.
const CACHE: &str = "private, max-age=86400";

/// The app's file at `rel` (a folder: its `index.html`).
pub fn file(web: &Path, rel: &str, range: Option<&str>) -> Reply {
    let path = match within(web, rel, false) {
        Ok(path) if path.is_dir() => match path.join("index.html").canonicalize() {
            Ok(index) if index.starts_with(web) => index,
            Ok(_) => return empty(403),
            Err(_) => return empty(404),
        },
        Ok(path) => path,
        Err(code) => return empty(code),
    };
    send_file(&path, range, type_of(&path), CACHE).unwrap_or_else(|_| empty(404))
}

/// `dir`, canonical, if it holds a web build `octant-serve` can serve.
pub fn root(dir: &Path) -> Result<PathBuf, String> {
    let fail = |why: &str| format!("--web-dir {}: {why}", dir.display());
    let dir = dir.canonicalize().map_err(|e| fail(&e.to_string()))?;
    let html = std::fs::read_to_string(dir.join("index.html"))
        .map_err(|_| fail("no index.html: not an Octant web build"))?;
    // Trunk writes `from '<public url>octant-….js'`; only `./` works here.
    if !html.contains("from './") {
        return Err(fail(
            "built for a fixed address; build it with `trunk build --release --public-url ./`",
        ));
    }
    let has_wasm = std::fs::read_dir(&dir)
        .map_err(|e| fail(&e.to_string()))?
        .filter_map(Result::ok)
        .any(|e| e.file_name().to_string_lossy().ends_with(".wasm"));
    if !has_wasm {
        return Err(fail(
            "no .wasm file (only Brotli copies?); use a plain `trunk build` output",
        ));
    }
    Ok(dir)
}

fn type_of(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("md") => "text/markdown; charset=utf-8",
        Some("css") => "text/css",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}
