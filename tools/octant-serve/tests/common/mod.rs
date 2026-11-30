//! Helpers for the tests: a raw HTTP client, temp folders, a server.
#![allow(dead_code)] // each test file uses some

use octant_serve::{Mount, handle};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tiny_http::Server;

pub struct Reply {
    pub status: u16,
    pub head: String,
    pub body: Vec<u8>,
}

/// A raw HTTP/1.1 request (no client crate needed).
pub fn send(port: u16, method: &str, path: &str, extra: &str) -> Reply {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap_or_else(|e| panic!("{e}"));
    let request =
        format!("{method} {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n{extra}\r\n");
    stream
        .write_all(request.as_bytes())
        .unwrap_or_else(|e| panic!("{e}"));
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .unwrap_or_else(|e| panic!("{e}"));
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(raw.len());
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = raw.get(split + 4..).unwrap_or_default().to_vec();
    Reply { status, head, body }
}

pub fn get(port: u16, path: &str) -> Reply {
    send(port, "GET", path, "")
}

/// A temp folder: `data/` (served) with `x.nc`, `store.zarr/.zgroup`,
/// `store.zarr/g/`, a symlink out, and `secret.txt` beside it.
pub fn fixture(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("octant-serve-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let data = dir.join("data");
    std::fs::create_dir_all(data.join("store.zarr/g")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(data.join("x.nc"), b"0123456789abcdef").unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(data.join("store.zarr/.zgroup"), b"{}").unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(dir.join("secret.txt"), b"no").unwrap_or_else(|e| panic!("{e}"));
    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink(dir.join("secret.txt"), data.join("out.txt"));
    dir
}

/// Serves `path` on a free port; returns the port and the mount's prefix.
pub fn serve(path: &Path, follow_symlinks: bool) -> (u16, String, String) {
    serve_with(path, follow_symlinks, None)
}

pub fn serve_with(
    path: &Path,
    follow_symlinks: bool,
    web: Option<PathBuf>,
) -> (u16, String, String) {
    let (mut mount, inside) =
        Mount::of(path, "tok".into(), follow_symlinks).unwrap_or_else(|e| panic!("{e}"));
    mount.web = web;
    let server = Server::http("127.0.0.1:0").unwrap_or_else(|e| panic!("{e}"));
    let port = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .unwrap_or_default();
    let prefix = mount.prefix();
    let mount = Arc::new(mount);
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            let mount = Arc::clone(&mount);
            std::thread::spawn(move || handle(request, &mount));
        }
    });
    (port, prefix, inside)
}
