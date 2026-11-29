use super::loopback::on_this_machine;

#[test]
fn addresses_on_this_machine() {
    for url in [
        "http://127.0.0.1:48217/t/k/fs/0/x.nc",
        "http://localhost:5173/a.zarr",
        "HTTP://LOCALHOST/a.zarr",
        "http://127.1.2.3/a.zarr",
        "http://[::1]:8080/a.zarr",
        "http://user@127.0.0.1:1/a.zarr",
        "icechunk+http://127.0.0.1:48217/t/k/fs/0/repo",
        "http://127.0.0.1:48217/app/abc/index.html",
        "http://127.0.0.1",
    ] {
        assert!(on_this_machine(url), "{url}");
    }
}

#[test]
fn addresses_elsewhere() {
    for url in [
        "https://ndvis.github.io/octant/",
        "https://data.source.coop/bkr/cams/cams.icechunk",
        "icechunk+https://x.org/repo",
        "s3://bucket/a.zarr",
        "gs://bucket/a.zarr",
        "procedural://random",
        "https://127.example.com/a.zarr",
        "https://localhost.example.com/a.zarr",
        "http://x.org/?next=http://127.0.0.1",
        "http://10.0.0.1/a.zarr",
        "http://[2001:db8::1]/a.zarr",
        "/home/me/a.zarr",
        "",
    ] {
        assert!(!on_this_machine(url), "{url}");
    }
}

#[test]
fn a_plot_from_this_machine_has_no_link_an_external_one_does() {
    use crate::app::test_support::{write_array, write_coordinate};
    use serde_json::json;
    let store = std::sync::Arc::new(zarrs::storage::store::MemoryStore::new());
    write_array(&store, "t", &["lat", "lon"], &[2, 3], &[2, 3]);
    write_coordinate(&store, "lat", &[0.0, 10.0], json!({}));
    write_coordinate(&store, "lon", &[0.0, 10.0, 20.0], json!({}));
    let target = "https://loopback.test/t.zarr";
    let mut app = super::tests::app_of(store, target);
    super::tests::apply(&mut app, &format!("?src={target}&var=t"));
    assert!(app.can_share(), "an external store has a link");
    assert!(
        app.share_link()
            .is_some_and(|l| l.starts_with("https://ndvis.github.io/octant/?"))
    );
    for local in [
        "http://127.0.0.1:48217/t/k/fs/0/t.zarr",
        "http://localhost:9/t.zarr",
    ] {
        app.layers.base.selection_mut().store_target = local.into();
        assert!(!app.can_share(), "{local} has no link");
        assert_eq!(app.share_link(), None);
    }
}
