//! Overlay alignment while coordinates arrive: another variable's or
//! multiscale level's coordinates, of another length, are not this one's.

use super::alignment_tests::{base_of, dataset, regular};
use super::{Alignment, classify, overlay_selection};

#[test]
fn coordinates_of_another_length_count_as_not_arrived() {
    // The base's own coordinates arrived; the unscoped ones are another
    // level's (the last loaded), and sst's own have not arrived yet.
    let other_level = [
        ("t2m/lat", regular(-40.0, 20.0, 5)),
        ("t2m/lon", regular(0.0, 90.0, 4)),
        ("lat", regular(-40.0, 2.0, 50)),
        ("lon", regular(0.0, 9.0, 40)),
    ];
    let data = dataset("a", &other_level);
    let base = base_of(&data);
    let overlay = overlay_selection(&base, &data, 1).expect("overlay");
    assert_eq!(classify(&base, &overlay), Alignment::SameGrid);
    // From another dataset, nothing ties it to the base until they arrive.
    let elsewhere = overlay_selection(&base, &dataset("b", &other_level[2..]), 1);
    let elsewhere = elsewhere.expect("overlay");
    assert_eq!(classify(&base, &elsewhere), Alignment::IndexOnly);
}
