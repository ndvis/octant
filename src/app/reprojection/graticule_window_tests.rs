//! The graticule's window across the 180th meridian.

use super::{lon_lat_box, lon_limits, near_centre};
use crate::app::reprojection::DisplayProjection as D;
use crate::app::reprojection::display_tests::{ROBINSON_150, era5_in};
use crate::app::reprojection::graticule::GraticuleKey;
use crate::app::reprojection::{Reprojection, ReprojectionKey};
use crate::data::crs::lut::GeoBounds;

fn build(key: ReprojectionKey) -> Reprojection {
    Reprojection::build(key, [128, 64]).unwrap_or_else(|| panic!("no reprojection"))
}

/// The lon/lat box under a square of display x/y `half` wide around `(lon, lat)`.
fn box_around(r: &Reprojection, (lon, lat): (f64, f64), half: f64) -> Option<GeoBounds> {
    let (x, y) = r.mapping.display_xy(lon, lat)?;
    let part = GeoBounds {
        lon: [x - half, x + half],
        lat: [y - half, y + half],
    };
    lon_lat_box(r, part)
}

#[test]
fn longitudes_unwrap_around_the_centre() {
    assert_eq!(near_centre(-170.0, 175.0), 190.0);
    assert_eq!(near_centre(170.0, -175.0), -190.0);
    assert_eq!(near_centre(180.0, 0.0), 180.0);
    assert_eq!(near_centre(-180.0, 0.0), -180.0);
    assert_eq!(lon_limits([-30.0, 40.0]), [-180.0, 180.0]);
    assert_eq!(lon_limits([170.0, 200.0]), [5.0, 365.0]);
}

#[test]
fn a_view_across_the_180th_meridian_gets_a_fine_step() {
    let key = ReprojectionKey {
        display: Some(ROBINSON_150.into()),
        ..era5_in(&D::LonLat).key
    };
    let r = build(key);
    // About 10° of the display around 180°E on the equator.
    let half = 5.0_f64.to_radians() * 6_378_137.0;
    let b = box_around(&r, (180.0, 0.0), half).unwrap_or_else(|| panic!("no box"));
    assert!(b.lon[0] < 180.0 && 180.0 < b.lon[1], "{b:?}");
    assert!(b.lon[1] - b.lon[0] < 15.0, "{b:?}");
    let k = GraticuleKey::of(b);
    assert_eq!(k.step(), 2.0);
    // Its meridians past 180° land beside those short of it.
    let east = r.quad_of((182.0, 0.0));
    let west = r.quad_of((-178.0, 0.0));
    assert!(
        east.zip(west)
            .is_some_and(|(e, w)| (e.0 - w.0).abs() < 1e-5),
        "{east:?} {west:?}"
    );
}

#[test]
fn a_display_centred_on_0_keeps_its_window_within_180() {
    let r = era5_in(&D::Robinson);
    // A preset's x/y are in Earth radii: ±3 covers its whole world.
    let world = box_around(&r, (0.0, 0.0), 3.0).unwrap_or_else(|| panic!("no box"));
    assert_eq!(world.lon, [-180.0, 180.0]);
    // At the right edge the window stops at 180°.
    let k = GraticuleKey::of(GeoBounds {
        lon: [170.0, 180.0],
        lat: [-5.0, 5.0],
    });
    assert_eq!(k.bounds().lon[1], 180.0);
}
