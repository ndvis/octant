//! Standing in for an earlier `octant-serve` with the same token. Octant's
//! `ssh://` tunnels reconnect under the same port and token (`--token-stdin`)
//! so open datasets keep their address. After a laptop's sleep the host may
//! not yet know the old connection is gone, and the old server still holds
//! the port: the new one then keeps the session open and the forward reaches
//! the old server, which still serves.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// How often a stand-in checks that the old server still answers.
const CHECK: Duration = Duration::from_secs(30);

/// Whether a server on `host:port` answers `GET path` with `200`.
pub fn answers(host: &str, port: u16, path: &str) -> bool {
    let Some(addr) = (host, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
    else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut head = [0u8; 12];
    stream.read_exact(&mut head).is_ok() && head.starts_with(b"HTTP/1.1 200")
}

/// Waits while the old server answers `path`; the session (and so the
/// forward) lasts as long. Ends when it stops, so Octant reconnects to a
/// new one.
pub fn stand_in(host: &str, port: u16, path: &str) -> Result<(), String> {
    while answers(host, port, path) {
        std::thread::sleep(CHECK);
    }
    eprintln!("octant-serve: the server stood in for stopped, exiting");
    Ok(())
}
