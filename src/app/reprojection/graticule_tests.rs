//! The graticule's step, window and lines.

use super::{GraticuleKey, LINE_SAMPLES, polylines};
use crate::data::crs::lut::GeoBounds;

fn key(lon: [f64; 2], lat: [f64; 2]) -> GraticuleKey {
    GraticuleKey::of(GeoBounds { lon, lat })
}

#[test]
fn the_step_follows_the_visible_span() {
    let step = |span: f64| key([0.0, span], [0.0, 0.0]).step();
    assert_eq!(step(360.0), 30.0);
    assert_eq!(step(100.0), 15.0);
    assert_eq!(step(40.0), 10.0);
    assert_eq!(step(20.0), 5.0);
    assert_eq!(step(4.0), 1.0);
    assert_eq!(step(0.5), 0.1);
    assert_eq!(step(0.001), 0.01);
}

#[test]
fn the_window_snaps_out_a_step_and_stays_on_the_globe() {
    let world = key([-180.0, 180.0], [-90.0, 90.0]);
    assert_eq!(
        world.bounds(),
        GeoBounds {
            lon: [-180.0, 180.0],
            lat: [-90.0, 90.0]
        }
    );
    let k = key([12.3, 18.9], [40.2, 44.0]);
    assert_eq!(
        (k.step(), k.bounds()),
        (
            1.0,
            GeoBounds {
                lon: [11.0, 20.0],
                lat: [39.0, 45.0]
            }
        )
    );
    // A small pan inside the snapped steps keeps the same lines.
    assert_eq!(key([12.4, 18.8], [40.3, 43.9]), k);
}

#[test]
fn lines_run_across_the_window_without_the_poles() {
    let world = key([-180.0, 180.0], [-90.0, 90.0]);
    let (meridians, parallels) = world.lines();
    assert_eq!(meridians.count(), 13);
    let lats: Vec<f64> = parallels.collect();
    assert_eq!(lats, vec![-60.0, -30.0, 0.0, 30.0, 60.0]);
    // Each line its samples and a NaN pair.
    assert_eq!(polylines(world).len(), (13 + 5) * (LINE_SAMPLES + 1) * 2);
}
