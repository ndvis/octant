//! Tunnels with a stand-in `ssh`: a script that logs its arguments and acts
//! as the host would (serving, exiting, refusing).

use super::Tunnels;
use crate::utils::remote::launch::TunnelError;
use std::path::{Path, PathBuf};

/// `mode`: `serve`, `exits` (prints, then ends), `missing` (no
/// `octant-serve`), `denied` (login refused), `busy` (port taken once),
/// `old` (an `octant-serve` without `--token-stdin`), `elsewhere` (an
/// address outside the tunnel). Serves under the
/// token read from its input, as `octant-serve --token-stdin` does.
const MOCK: &str = r#"#!/bin/sh
dir=$(dirname "$0")
echo "$*" >> "$dir/calls"
n=$(wc -l < "$dir/calls")
while [ "$1" != "--" ]; do
  if [ "$1" = "-L" ]; then L=${2%%:*}; fi
  shift
done
read -r tok
mode=$(cat "$dir/mode")
case "$mode" in
  missing) echo "octant-serve: not found" >&2; exit 127 ;;
  denied) echo "me@hpc: Permission denied (publickey)." >&2; exit 255 ;;
  old) echo "octant-serve: unknown option --token-stdin"; exit 2 ;;
  elsewhere)
    printf '{"port":%s,"target_url":"/Users/me/secret.nc"}\r\n' "$L"
    printf '{"port":%s,"target_url":"http://intranet/t/%s/fs/x"}\r\n' "$L" "$tok"
    printf '{"port":%s,"target_url":"http://127.0.0.1:%s/t/%s/fs/../x"}\r\n' "$L" "$L" "$tok"
    exit 1 ;;
  busy) if [ "$n" -eq 1 ]; then
          echo "octant-serve: cannot listen on 127.0.0.1:$L: Address already in use"; exit 1
        fi ;;
esac
echo "$tok"
printf '{"port":%s,"target_url":"http://127.0.0.1:%s/t/%s/fs/d/x.nc"}\r\n' "$L" "$L" "$tok"
[ "$mode" = exits ] && exit 0
echo $$ > "$dir/pid"
exec sleep 30
"#;

/// A temp folder holding the stand-in `ssh` in `mode`.
fn mock(name: &str, mode: &str) -> (PathBuf, Tunnels) {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("octant-tunnel-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    let ssh = dir.join("ssh");
    std::fs::write(&ssh, MOCK).unwrap_or_else(|e| panic!("{e}"));
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(dir.join("mode"), mode).unwrap_or_else(|e| panic!("{e}"));
    (dir, Tunnels::new(ssh))
}

fn calls(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("calls"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

const URL: &str = "ssh://me@hpc:2222/~/runs/my run.nc";

#[test]
fn one_login_per_address_and_its_arguments() {
    let (dir, tunnels) = mock("serve", "serve");
    assert!(!tunnels.live(URL), "nothing open yet");
    let first = tunnels.resolve(URL).unwrap_or_else(|e| panic!("{e}"));
    assert!(tunnels.live(URL), "open: reachable without a login");
    assert!(first.starts_with("http://127.0.0.1:"), "{first}");
    assert!(
        first.ends_with("/fs/d/x.nc") && first.len() > 60,
        "token in it: {first}"
    );
    assert_eq!(
        tunnels.resolve(URL),
        Ok(first.clone()),
        "the live tunnel is reused"
    );
    let log = calls(&dir);
    assert_eq!(log.len(), 1, "{log:?}");
    let args = &log[0];
    for part in [
        "-tt ",
        "ExitOnForwardFailure=yes",
        "-p 2222",
        "-- me@hpc sh -c ",
    ] {
        assert!(args.contains(part), "{part} in {args}");
    }
    assert!(args.ends_with(" ~/'runs/my run.nc'"), "path quoted: {args}");
    assert_eq!(
        tunnels.release(URL),
        Some(first.clone()),
        "its address, to release its stores"
    );
    assert_eq!(tunnels.release(URL), None, "released once");
    assert!(!tunnels.live(URL), "released: gone");
    let pid = std::fs::read_to_string(dir.join("pid")).unwrap_or_default();
    let alive = std::process::Command::new("kill")
        .args(["-0", pid.trim()])
        .status();
    assert!(
        alive.is_ok_and(|s| !s.success()),
        "released: ssh {pid} stopped"
    );
    let _ = tunnels.resolve(URL);
    assert_eq!(calls(&dir).len(), 2, "released: a new login");
    tunnels.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_dead_tunnel_is_opened_again() {
    let (dir, tunnels) = mock("exits", "exits");
    let first = tunnels.resolve(URL).unwrap_or_else(|e| panic!("{e}"));
    std::thread::sleep(std::time::Duration::from_millis(200));
    tunnels.reconnect_dead();
    assert_eq!(calls(&dir).len(), 2, "the watcher reconnected");
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(
        tunnels.resolve(URL),
        Ok(first),
        "same port and token: same address"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn released_while_reconnecting_still_names_its_address() {
    let (dir, tunnels) = mock("reconnecting", "serve");
    let first = tunnels.resolve(URL).unwrap_or_else(|e| panic!("{e}"));
    let slot = super::lock(&tunnels.open).get(URL).cloned();
    let Some(slot) = slot else {
        panic!("no entry for {URL}");
    };
    // The watcher holds the entry while it reconnects.
    let _connecting = super::lock(&slot.entry);
    assert_eq!(tunnels.release(URL), Some(first), "its stores released too");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn failures_say_why() {
    let (dir, tunnels) = mock("missing", "missing");
    assert_eq!(
        tunnels.resolve(URL),
        Err(TunnelError::NotInstalled("me@hpc".into()))
    );
    let _ = std::fs::remove_dir_all(dir);
    let (dir, tunnels) = mock("denied", "denied");
    match tunnels.resolve(URL) {
        Err(TunnelError::Failed(why)) => {
            assert!(why.contains("Permission denied"), "{why}");
            assert!(
                !why.contains("fs/d"),
                "no address or token in errors: {why}"
            );
        }
        other => panic!("{other:?}"),
    }
    tunnels.reconnect_dead();
    assert_eq!(calls(&dir).len(), 1, "never opened: not retried");
    let _ = std::fs::remove_dir_all(dir);
    let (dir, tunnels) = mock("elsewhere", "elsewhere");
    assert!(
        matches!(tunnels.resolve(URL), Err(TunnelError::Failed(_))),
        "only the tunnel's own address is taken"
    );
    let _ = std::fs::remove_dir_all(dir);
    let (dir, tunnels) = mock("old", "old");
    assert_eq!(
        tunnels.resolve(URL),
        Err(TunnelError::Outdated("me@hpc".into()))
    );
    let _ = std::fs::remove_dir_all(dir);
    let tunnels = Tunnels::new("/nonexistent/ssh".into());
    assert_eq!(tunnels.resolve(URL), Err(TunnelError::NoSsh));
    assert!(matches!(
        tunnels.resolve("ssh://-oProxyCommand=id/x"),
        Err(TunnelError::Failed(_))
    ));
}

#[test]
fn a_port_taken_on_the_host_is_tried_again() {
    let (dir, tunnels) = mock("busy", "busy");
    assert!(tunnels.resolve(URL).is_ok());
    assert_eq!(calls(&dir).len(), 2, "second port");
    tunnels.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

/// Against a real host, by hand: `OCTANT_SSH_TEST_URL=ssh://host/path/file.nc
/// cargo test --lib real_host -- --ignored --nocapture`. Opens the tunnel
/// with the system `ssh` and reads the file's first bytes through it.
#[test]
#[ignore = "needs a host with octant-serve; set OCTANT_SSH_TEST_URL"]
fn real_host() {
    use std::io::{Read, Write};
    let Ok(url) = std::env::var("OCTANT_SSH_TEST_URL") else {
        panic!("set OCTANT_SSH_TEST_URL=ssh://host/path/to/file");
    };
    let tunnels = Tunnels::new("ssh".into());
    let address = tunnels.resolve(&url).unwrap_or_else(|e| panic!("{e}"));
    println!("tunnel: {address}");
    let rest = address.split_once("://").map_or("", |(_, r)| r);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let mut stream = std::net::TcpStream::connect(host).unwrap_or_else(|e| panic!("{e}"));
    let request = format!(
        "GET /{path} HTTP/1.1\r\nHost: {host}\r\nRange: bytes=0-15\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .unwrap_or_else(|e| panic!("{e}"));
    let mut reply = Vec::new();
    let _ = stream.read_to_end(&mut reply);
    let text = String::from_utf8_lossy(&reply);
    println!("{text}");
    assert!(text.starts_with("HTTP/1.1 206"), "{text}");
    tunnels.shutdown();
}
