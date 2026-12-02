//! The server over real HTTP, on temp folders.

mod common;

use common::{fixture, get, send, serve};
use octant_serve::{Mount, WEB_APP, read_token, web_link};

#[test]
fn ranges_heads_and_errors() {
    let dir = fixture("ranges");
    let (port, prefix, _) = serve(&dir.join("data"), false);
    let file = format!("{prefix}x.nc");
    let r = send(port, "GET", &file, "Range: bytes=2-5\r\n");
    assert_eq!((r.status, r.body.as_slice()), (206, &b"2345"[..]));
    assert!(r.head.contains("Content-Range: bytes 2-5/16"), "{}", r.head);
    assert!(
        r.head.contains("Access-Control-Allow-Origin: *"),
        "{}",
        r.head
    );
    let r = send(port, "HEAD", &file, "");
    assert_eq!(r.status, 200);
    assert!(r.head.contains("Content-Length: 16"), "{}", r.head);
    assert!(r.body.is_empty());
    assert_eq!(get(port, &file).body, b"0123456789abcdef");
    // Past tiny_http's 32 KiB chunked threshold the length must still be sent.
    let big = vec![7u8; 100_000];
    std::fs::write(dir.join("data/big.nc"), &big).unwrap_or_else(|e| panic!("{e}"));
    let r = send(port, "HEAD", &format!("{prefix}big.nc"), "");
    assert!(r.head.contains("Content-Length: 100000"), "{}", r.head);
    assert!(!r.head.contains("Transfer-Encoding"), "{}", r.head);
    assert_eq!(get(port, &format!("{prefix}big.nc")).body, big);
    assert_eq!(send(port, "GET", &file, "Range: bytes=99-\r\n").status, 416);
    assert_eq!(get(port, &format!("{prefix}missing")).status, 404);
    assert_eq!(
        get(port, &format!("{prefix}store.zarr")).status,
        404,
        "a folder is no file"
    );
    assert_eq!(
        send(port, "POST", &file, "Content-Length: 0\r\n").status,
        405
    );
    let r = send(
        port,
        "OPTIONS",
        &file,
        "Access-Control-Request-Private-Network: true\r\n",
    );
    assert_eq!(r.status, 204);
    assert!(
        r.head
            .contains("Access-Control-Allow-Private-Network: true"),
        "{}",
        r.head
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn nothing_outside_the_folder_or_token() {
    let dir = fixture("outside");
    let (port, prefix, _) = serve(&dir.join("data"), false);
    assert_eq!(get(port, &format!("{prefix}..%2Fsecret.txt")).status, 403);
    assert_eq!(get(port, &format!("{prefix}%2E%2E/secret.txt")).status, 403);
    assert_eq!(
        get(port, "/t/wrong/fs/data/x.nc").status,
        404,
        "wrong token"
    );
    assert_eq!(
        get(port, "/t/tok/fs/other/x.nc").status,
        404,
        "wrong folder name"
    );
    #[cfg(unix)]
    assert_eq!(
        get(port, &format!("{prefix}out.txt")).status,
        403,
        "symlink out"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn symlinks_out_only_when_asked() {
    let dir = fixture("follow");
    let (port, prefix, _) = serve(&dir.join("data"), true);
    assert_eq!(get(port, &format!("{prefix}out.txt")).body, b"no");
    assert_eq!(
        get(port, &format!("{prefix}..%2Fsecret.txt")).status,
        403,
        ".. never"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn folder_listing() {
    let dir = fixture("listing");
    let (port, prefix, _) = serve(&dir.join("data"), false);
    let r = get(port, &format!("{prefix}store.zarr/?octant=list"));
    assert_eq!(r.status, 200);
    let mut entries: Vec<serde_json::Value> = serde_json::from_slice(&r.body).unwrap_or_default();
    entries.sort_by_key(|e| e["name"].as_str().unwrap_or_default().to_owned());
    assert_eq!(
        serde_json::Value::Array(entries),
        serde_json::json!([
            { "name": ".zgroup", "is_dir": false, "size": 2 },
            { "name": "g", "is_dir": true, "size": 0 },
        ])
    );
    assert_eq!(
        get(port, &format!("{prefix}store.zarr/g/?octant=list")).body,
        b"[]"
    );
    assert_eq!(get(port, &format!("{prefix}x.nc?octant=list")).status, 400);
    assert_eq!(get(port, &format!("{prefix}nope/?octant=list")).status, 404);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_serves_its_folder_a_folder_itself() {
    let dir = fixture("mounts");
    let (_, prefix, inside) = serve(&dir.join("data/x.nc"), false);
    assert_eq!(
        (prefix.as_str(), inside.as_str()),
        ("/t/tok/fs/data/", "x.nc")
    );
    let (_, prefix, inside) = serve(&dir.join("data/store.zarr"), false);
    assert_eq!(
        (prefix.as_str(), inside.as_str()),
        ("/t/tok/fs/store.zarr/", "")
    );
    let (mount, _) = Mount::of(&dir.join("data/store.zarr"), "tok".into(), false)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        mount.url("http://h:1", ""),
        "http://h:1/t/tok/fs/store.zarr/"
    );
    std::fs::write(dir.join("data/store.zarr/repo"), b"").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        mount.url("http://h:1", ""),
        "icechunk+http://h:1/t/tok/fs/store.zarr/",
        "Icechunk marked"
    );
    #[cfg(unix)]
    {
        let link = dir.join("data/out.txt");
        assert!(
            Mount::of(&link, "tok".into(), false).is_err(),
            "a symlink out of its folder is refused up front, not with a 403 later"
        );
        let (_, prefix, inside) = serve(&link, true);
        assert_eq!(
            (prefix.as_str(), inside.as_str()),
            ("/t/tok/fs/data/", "out.txt"),
            "a symlinked file keeps its own name and folder"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn web_links_escape_what_a_query_would_misread() {
    assert_eq!(
        web_link(WEB_APP, "http://127.0.0.1:8765/t/k/fs/data/run.nc"),
        "https://ndvis.github.io/octant/?src=http://127.0.0.1:8765/t/k/fs/data/run.nc"
    );
    assert_eq!(
        web_link(WEB_APP, "icechunk+http://127.0.0.1:1/t/k/fs/my%20repo/"),
        "https://ndvis.github.io/octant/?src=icechunk%2Bhttp://127.0.0.1:1/t/k/fs/my%2520repo/"
    );
}

#[test]
fn tokens_from_input_are_checked() {
    let token = "0123456789abcdef0123456789abcdef";
    assert_eq!(
        read_token(format!("{token}\r\n").as_bytes()),
        Ok(token.into())
    );
    for bad in [
        "",
        "short\n",
        "../../etc/passwd/xxxxxxxx\n",
        "0123456789abcdef 01\n",
    ] {
        assert!(read_token(bad.as_bytes()).is_err(), "{bad:?}");
    }
}
