//! A reconnect whose port its own earlier server still holds stands in for
//! it; anything else on the port is an error, as before.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};

/// `octant-serve --json --token-stdin --port port path`, and its first line
/// (empty when it exited instead).
fn start(port: u16, token: &str, path: &Path) -> (Child, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_octant-serve"))
        .args(["--json", "--token-stdin", "--port", &port.to_string()])
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|e| panic!("{e}"));
    if let Some(input) = child.stdin.as_mut() {
        let _ = writeln!(input, "{token}");
    }
    let mut line = String::new();
    if let Some(out) = child.stdout.take() {
        let _ = BufReader::new(out).read_line(&mut line);
    }
    (child, line)
}

#[test]
fn a_reconnect_stands_in_for_its_own_earlier_server() {
    let dir = std::env::temp_dir().join(format!("octant-serve-adopt-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("data")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(dir.join("data/x.nc"), b"0123").unwrap_or_else(|e| panic!("{e}"));
    let file = dir.join("data/x.nc");
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .unwrap_or_else(|e| panic!("{e}"));
    let token = "0123456789abcdef0123456789abcdef";
    let (mut first, line) = start(port, token, &file);
    assert!(line.contains(&format!("\"port\":{port}")), "{line}");
    let (mut again, line) = start(port, token, &file);
    assert!(
        line.contains(&format!("\"port\":{port}")),
        "stands in: {line}"
    );
    assert!(
        matches!(again.try_wait(), Ok(None)),
        "keeps the session open"
    );
    let (mut stranger, line) = start(port, "ffffffffffffffffffffffffffffffff", &file);
    assert_eq!(line, "", "another token: cannot listen");
    assert!(stranger.wait().is_ok_and(|s| !s.success()));
    for child in [&mut first, &mut again] {
        let _ = child.kill();
        let _ = child.wait();
    }
    let _ = std::fs::remove_dir_all(dir);
}
