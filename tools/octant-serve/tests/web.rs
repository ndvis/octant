//! `--web-dir`: Octant's web app served beside the data.

mod common;

use common::{fixture, get, serve, serve_with};
use octant_serve::web_root;

#[test]
fn the_web_app_beside_the_data() {
    let dir = fixture("web");
    let web = dir.join("web");
    std::fs::create_dir_all(web.join("fonts")).unwrap_or_else(|e| panic!("{e}"));
    let html = "<script type=module>import init from './octant-1.js';</script>";
    std::fs::write(web.join("index.html"), html).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(web.join("octant-1_bg.wasm"), b"\0asm").unwrap_or_else(|e| panic!("{e}"));
    let root = web_root(&web).unwrap_or_else(|e| panic!("{e}"));
    let (port, _, _) = serve_with(&dir.join("data"), false, Some(root));
    let r = get(port, "/t/tok/app/");
    assert_eq!((r.status, r.body.as_slice()), (200, html.as_bytes()));
    assert!(r.head.contains("Content-Type: text/html"), "{}", r.head);
    let r = get(port, "/t/tok/app/octant-1_bg.wasm");
    assert!(
        r.head.contains("Content-Type: application/wasm"),
        "{}",
        r.head
    );
    assert_eq!(get(port, "/t/tok/app/..%2Fsecret.txt").status, 403);
    assert_eq!(get(port, "/t/wrong/app/").status, 404, "wrong token");
    assert_eq!(
        get(port, "/t/tok/fs/data/x.nc").status,
        200,
        "data still served"
    );
    let (port, _, _) = serve(&dir.join("data"), false);
    assert_eq!(get(port, "/t/tok/app/").status, 404, "no --web-dir");
    // Builds it cannot serve are refused up front.
    std::fs::write(
        web.join("index.html"),
        "import init from '/octant/octant-1.js'",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(web_root(&web).is_err(), "fixed public url");
    std::fs::write(web.join("index.html"), html).unwrap_or_else(|e| panic!("{e}"));
    std::fs::remove_file(web.join("octant-1_bg.wasm")).unwrap_or_else(|e| panic!("{e}"));
    assert!(web_root(&web).is_err(), "Brotli copies only");
    let _ = std::fs::remove_dir_all(dir);
}
