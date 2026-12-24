//! A plot of combined variables travels in its link by name, its channels'
//! windows included.

use super::tests::{app_of, apply};
use crate::app::OctantApp;
use crate::app::test_support::{write_array, write_coordinate};

const SRC: &str = "https://share.test/combined.zarr";

/// `red`, `green` and `blue(lat, lon)`.
fn colors_app() -> OctantApp {
    let store = std::sync::Arc::new(zarrs::storage::store::MemoryStore::new());
    for name in ["red", "green", "blue"] {
        write_array(&store, name, &["lat", "lon"], &[3, 2], &[3, 2]);
    }
    write_coordinate(&store, "lat", &[10.0, 20.0, 40.0], serde_json::json!({}));
    write_coordinate(&store, "lon", &[0.0, 90.0], serde_json::json!({}));
    app_of(store, SRC)
}

#[test]
fn combined_variables_plot_the_same_again() {
    let mut first = colors_app();
    let link = format!("?src={SRC}&var=rgb(red,green,blue)&lat=20..40");
    apply(&mut first, &link);
    let composite = &mut first.layers.base.composite;
    assert!(composite.enabled);
    composite.channel_configs[1].window = Some((0.5, 2.5));
    let link = first.share_link().unwrap_or_default();
    for part in [
        "var=rgb(",
        "band=red..blue",
        "lat=20..40",
        "green:00ff00:0.5..2.5",
    ] {
        assert!(link.contains(part), "{part} missing from {link}");
    }

    let mut second = colors_app();
    apply(&mut second, &link);
    let (a, b) = (&first.layers.base, &second.layers.base);
    assert_eq!(b.composite, a.composite);
    assert_eq!(second.share_link().unwrap_or_default(), link);
}
