//! Reprojections into a preset display (`mapping.rs`).

use super::{DataEdges, DisplayProjection as D, Reprojection, ReprojectionKey};

/// A global 0.25° grid on 0..360 (ERA5-like), its outer cell edges.
const ERA5: DataEdges = DataEdges {
    left: -0.125,
    right: 359.875,
    top: 90.125,
    bottom: -90.125,
};

fn era5_in(display: &D) -> Reprojection {
    let key = ReprojectionKey {
        proj4: "+proj=longlat +datum=WGS84 +no_defs".into(),
        edges: ERA5,
        display: display.proj4(),
        geographic: true,
    };
    Reprojection::build(key, [128, 64]).unwrap_or_else(|| panic!("no reprojection"))
}

/// The data's u/v of a lon/lat on `ERA5`.
fn era5_uv(lon: f64, lat: f64) -> (f32, f32) {
    let (x, y) = (lon.rem_euclid(360.0), lat);
    let (u, v) = ERA5.uv(x, y);
    (u as f32, v as f32)
}

fn close(a: (f32, f32), b: (f32, f32), tol: f32) -> bool {
    (a.0 - b.0).abs() < tol && (a.1 - b.1).abs() < tol
}

#[test]
fn equal_earth_reaches_its_published_world_extent() {
    // EPSG:8857's bounds: ±17 243 959.06 m by ±8 392 927.6 m (x/y in Earth radii).
    let a = 6_378_137.0;
    let r = era5_in(&D::EqualEarth);
    let east = a * r.mapping.from_lon_lat(180.0, 0.0).map_or(0.0, |p| p.0);
    let north = a * r.mapping.from_lon_lat(0.0, 90.0).map_or(0.0, |p| p.1);
    assert!((east - 17_243_959.06).abs() < 1.0, "{east}");
    assert!((north - 8_392_927.6).abs() < 1.0, "{north}");
    let [x, y] = [r.bounds.lon, r.bounds.lat].map(|b| b.map(|v| v * a));
    assert!(
        (x[1] - east).abs() < 1e-3 && (x[0] + east).abs() < 1e-3,
        "{x:?}"
    );
    assert!(
        (y[1] - north).abs() < 1e-3 && (y[0] + north).abs() < 1e-3,
        "{y:?}"
    );
}

#[test]
fn under_a_gpu_display_the_table_is_over_lon_lat() {
    let r = era5_in(&D::EqualEarth);
    let d = r.table.display;
    assert_eq!(
        d.kind,
        crate::plots::display_projection::GpuDisplay::EqualEarth.kind()
    );
    let corners = |b: crate::data::crs::lut::GeoBounds| {
        [b.lon[0], b.lat[1], b.lon[1], b.lat[0]].map(|v| v as f32)
    };
    assert_eq!(
        (d.display_box, d.table_box),
        (corners(r.bounds), corners(r.geo))
    );
    let (nx, ny) = (r.table.nx as usize, r.table.ny as usize);
    let node = |i: usize, j: usize| (r.table.u[j * nx + i], r.table.v[j * nx + i]);
    let g = r.geo;
    for (i, j) in [(0, 0), (nx / 2, ny / 2), (40, 20), (nx - 1, ny - 1)] {
        let lon = g.lon[0] + (g.lon[1] - g.lon[0]) * i as f64 / (nx - 1) as f64;
        let lat = g.lat[1] - (g.lat[1] - g.lat[0]) * j as f64 / (ny - 1) as f64;
        let exact = r.data_uv_at((lon, lat)).map(|(u, v)| (u as f32, v as f32));
        assert!(
            exact.is_some_and(|e| close(node(i, j), e, 1e-5)),
            "{i},{j}: {exact:?}"
        );
    }
}

#[test]
fn switching_between_gpu_displays_builds_no_table() {
    let r = era5_in(&D::EqualEarth);
    for display in [D::Robinson, D::Mollweide, D::LonLat] {
        let key = ReprojectionKey {
            display: display.proj4(),
            ..r.key.clone()
        };
        let moved = r
            .with_display(&key)
            .unwrap_or_else(|| panic!("{display:?} not reused"));
        assert!(
            std::sync::Arc::ptr_eq(&moved.table.u, &r.table.u),
            "{display:?}"
        );
        assert_eq!(moved.bounds, era5_in(&display).bounds, "{display:?}");
    }
    // Other data, or a display composed on the CPU, is built again.
    let other = ReprojectionKey {
        edges: DataEdges { top: 80.0, ..ERA5 },
        ..r.key.clone()
    };
    assert!(r.with_display(&other).is_none());
    let custom = ReprojectionKey {
        display: Some(ROBINSON_150.into()),
        ..r.key.clone()
    };
    assert!(r.with_display(&custom).is_none());
}

/// A display no shader draws: composed into the table on the CPU.
const ROBINSON_150: &str = "+proj=robin +lon_0=150 +datum=WGS84 +units=m +no_defs";

#[test]
fn a_display_without_a_shader_is_composed_on_the_cpu() {
    let key = ReprojectionKey {
        display: Some(ROBINSON_150.into()),
        ..era5_in(&D::LonLat).key
    };
    let r = Reprojection::build(key, [128, 64]).unwrap_or_else(|| panic!("no reprojection"));
    assert!(r.mapping.composed() && r.mapping.gpu().is_none());
    assert_eq!(r.table.display, crate::plots::QuadDisplay::default());
    let nx = r.table.nx as usize;
    // The box's corner lies outside the outline: off the data.
    assert_eq!((r.table.u[0], r.table.v[0]), (-2.0, -2.0));
    for (lon, lat) in [(150.0, 0.0), (-30.5, 40.0), (100.0, -70.0)] {
        let data = era5_uv(lon, lat);
        let back = r.quad_uv(data).and_then(|q| r.data_uv(q));
        assert!(
            back.is_some_and(|b| close(b, data, 1e-5)),
            "{lon},{lat}: {back:?}"
        );
    }
    assert!(nx == 128);
}

#[test]
fn a_lon_lat_grid_in_equal_earth_lands_where_its_lon_lat_says() {
    let r = era5_in(&D::EqualEarth);
    // West of Greenwich reads the data's east end (0..360).
    for (lon, lat) in [(30.0, 45.0), (-30.0, 0.0), (179.0, -60.0), (-120.0, 80.0)] {
        let data = era5_uv(lon, lat);
        let at = r.data_uv_at((lon, lat)).map(|(u, v)| (u as f32, v as f32));
        assert!(
            at.is_some_and(|a| close(a, data, 1e-6)),
            "{lon},{lat}: {at:?}"
        );
        let quad = r
            .quad_uv(data)
            .unwrap_or_else(|| panic!("no quad at {lon},{lat}"));
        let shown = r
            .lon_lat(quad)
            .unwrap_or_else(|| panic!("no lon/lat at {quad:?}"));
        let lon_err = ((shown.0 - lon + 540.0).rem_euclid(360.0) - 180.0).abs();
        assert!(
            lon_err < 1e-3 && (shown.1 - lat).abs() < 1e-3,
            "{lon},{lat} → {shown:?}"
        );
    }
}

#[test]
fn robinson_and_mollweide_round_trip_up_to_the_poles_and_seam() {
    for display in [D::Robinson, D::Mollweide, D::EqualEarth] {
        let r = era5_in(&display);
        for (lon, lat) in [
            (0.0, 0.0),
            (179.5, 10.0),
            (-179.5, -10.0),
            (45.0, 85.0),
            (-90.0, -85.0),
        ] {
            let data = era5_uv(lon, lat);
            let quad = r.quad_uv(data);
            let back = quad.and_then(|q| r.data_uv(q));
            assert!(
                back.is_some_and(|b| close(b, data, 1e-5)),
                "{display:?} {lon},{lat}: {quad:?} → {back:?}"
            );
        }
    }
}

#[test]
fn mollweide_has_no_lon_lat_outside_its_ellipse() {
    let r = era5_in(&D::Mollweide);
    assert_eq!(r.lon_lat((0.0, 0.0)), None);
    assert_eq!(r.lon_lat((1.0, 1.0)), None);
    assert_eq!(r.data_uv((0.02, 0.02)), None);
    assert!(r.lon_lat((0.5, 0.5)).is_some());
}

#[test]
fn turning_the_orthographic_globe_changes_only_its_centre() {
    use super::OrthoCentre;
    let r = era5_in(&D::EqualEarth);
    let at = |lon, lat| ReprojectionKey {
        display: Some(OrthoCentre::new(lon, lat).proj4),
        ..r.key.clone()
    };
    let europe = r
        .with_display(&at(10.0, 50.0))
        .unwrap_or_else(|| panic!("no ortho"));
    let disc = crate::data::crs::lut::GeoBounds {
        lon: [-1.0, 1.0],
        lat: [-1.0, 1.0],
    };
    assert_eq!(europe.bounds, disc);
    let pacific = europe
        .with_display(&at(-150.0, 0.0))
        .unwrap_or_else(|| panic!("no turn"));
    let centre = [(-150f64).to_radians() as f32, 0.0];
    assert_eq!(europe.turned_to(&pacific), Some(centre));
    assert_eq!(pacific.table.display.centre, centre);
    // From another display the heatmap is built again.
    assert_eq!(r.turned_to(&europe), None);
    let paris = europe.lon_lat((0.5, 0.5)).unwrap_or_default();
    assert!(
        (paris.0 - 10.0).abs() < 1e-6 && (paris.1 - 50.0).abs() < 1e-6,
        "{paris:?}"
    );
}

#[test]
fn overlays_follow_the_base_reprojection_they_share() {
    use super::OrthoCentre;
    use super::renderers::{Change, change};
    use std::sync::Arc;
    let r = era5_in(&D::EqualEarth);
    let at = |lon, lat| ReprojectionKey {
        display: Some(OrthoCentre::new(lon, lat).proj4),
        ..r.key.clone()
    };
    let europe = Arc::new(
        r.with_display(&at(10.0, 50.0))
            .unwrap_or_else(|| panic!("no ortho")),
    );
    let pacific = Arc::new(
        europe
            .with_display(&at(-150.0, 0.0))
            .unwrap_or_else(|| panic!("no turn")),
    );
    let robinson = Arc::new(era5_in(&D::Robinson));
    assert_eq!(change(None, None), Change::Same);
    assert_eq!(change(Some(&europe), Some(&europe)), Change::Same);
    let centre = [(-150f64).to_radians() as f32, 0.0];
    assert_eq!(change(Some(&europe), Some(&pacific)), Change::Turn(centre));
    assert_eq!(change(Some(&europe), Some(&robinson)), Change::Rebuild);
    assert_eq!(change(None, Some(&europe)), Change::Rebuild);
    assert_eq!(change(Some(&europe), None), Change::Rebuild);
}
