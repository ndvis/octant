//! `Projection` against PROJ and `SourceLut` over real extents: SoilGrids (Goode
//! Homolosine), a Sentinel-2 UTM tile, NSIDC's polar stereographic grid.

use super::lut::{GeoBounds, SourceLut};
use super::projection::Projection;

const IGH: &str = "+proj=igh +lon_0=0 +x_0=0 +y_0=0 +ellps=WGS84 +units=m +no_defs";
const UTM36N: &str = "+proj=utm +zone=36 +datum=WGS84 +units=m +no_defs";
const NSIDC_NORTH: &str =
    "+proj=stere +lat_0=90 +lat_ts=70 +lon_0=-45 +k=1 +x_0=0 +y_0=0 +datum=WGS84 +units=m +no_defs";
const LONLAT: &str = "+proj=longlat +datum=WGS84 +no_defs";

/// SoilGrids' level-0 extent (cell edges, metres).
const SOILGRIDS_X: [f64; 2] = [-20_037_500.0, 20_012_500.0];
const SOILGRIDS_Y: [f64; 2] = [-6_249_250.0, 8_600_750.0];

fn projection(proj4: &str) -> Projection {
    Projection::from_proj4(proj4).unwrap_or_else(|| panic!("{proj4} not read"))
}

fn table(proj4: &str, x: [f64; 2], y: [f64; 2], nodes: [usize; 2]) -> (GeoBounds, SourceLut) {
    let p = projection(proj4);
    let bounds = GeoBounds::of_extent(&p, x, y).unwrap_or_else(|| panic!("no bounds"));
    let lut =
        SourceLut::build(&p, bounds, nodes[0], nodes[1]).unwrap_or_else(|| panic!("no table"));
    (bounds, lut)
}

/// Centre lon/lat of every cell flagged `nearest`.
fn flagged(bounds: GeoBounds, lut: &SourceLut) -> Vec<(f64, f64)> {
    let (cx, cy) = (lut.nx - 1, lut.ny - 1);
    let at = |r: [f64; 2], k: usize, n: usize| r[0] + (r[1] - r[0]) * (k as f64 + 0.5) / n as f64;
    (lut.nearest.iter().enumerate())
        .filter(|(_, f)| **f == 1)
        .map(|(k, _)| {
            let lon = at(bounds.lon, k % cx, cx);
            (lon, at([bounds.lat[1], bounds.lat[0]], k / cx, cy))
        })
        .collect()
}

fn close(got: Option<(f64, f64)>, want: (f64, f64), tol: f64) -> bool {
    got.is_some_and(|(a, b)| (a - want.0).abs() < tol && (b - want.1).abs() < tol)
}

#[test]
fn projections_match_proj() {
    // PROJ 9.8.1 (pyproj), EPSG:4326 → EPSG:32636 and EPSG:3413.
    let utm = projection(UTM36N);
    let got = utm.forward(33.0, 50.0);
    assert!(
        close(got, (500_000.0, 5_538_630.702_867_474), 1e-3),
        "{got:?}"
    );
    let got = utm.forward(30.5, 49.2);
    assert!(
        close(got, (317_885.342_807_502, 5_452_697.744_582_471), 1e-3),
        "{got:?}"
    );
    let back = utm.inverse(317_885.342_807_502, 5_452_697.744_582_471);
    assert!(close(back, (30.5, 49.2), 1e-8), "{back:?}");
    let polar = projection(NSIDC_NORTH);
    let got = polar.forward(-45.0, 70.0);
    assert!(close(got, (0.0, -2_187_927.649_279_021), 1e-3), "{got:?}");
    let got = polar.forward(100.0, 80.0);
    assert!(
        close(got, (622_858.294_340_002, 889_533.831_544_467), 1e-3),
        "{got:?}"
    );
    // Geographic CRSs stay in degrees; +180 is not wrapped to -180.
    let lonlat = projection(LONLAT);
    assert!(close(lonlat.forward(12.5, -33.0), (12.5, -33.0), 1e-9));
    assert!(close(lonlat.inverse(180.0, 0.0), (180.0, 0.0), 1e-9));
    assert!(close(
        projection(IGH).inverse(5.0e6, 2.0e6),
        (45.680_369_150_476_1, 17.966_305_682_390_427),
        1e-9
    ));
}

#[test]
fn projections_cross_threads() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Projection>();
    send_sync::<SourceLut>();
}

#[test]
fn soilgrids_table_covers_the_globe_and_flags_only_the_interruptions() {
    let (bounds, lut) = table(IGH, SOILGRIDS_X, SOILGRIDS_Y, SourceLut::NODES);
    assert_eq!(bounds.lon, [-180.0, 180.0]);
    // PROJ puts the bottom edge's centre at 57.0047° S; the top edge reaches the Arctic.
    assert!(
        bounds.lat[0] < -57.0047 && bounds.lat[0] > -60.0,
        "{bounds:?}"
    );
    assert!(bounds.lat[1] > 85.0 && bounds.lat[1] <= 90.0, "{bounds:?}");
    let cells = flagged(bounds, &lut);
    let on_cut = |(lon, lat): (f64, f64)| {
        let cuts: &[f64] = if lat > 0.0 {
            &[-40.0]
        } else {
            &[-100.0, -20.0, 80.0]
        };
        cuts.iter().any(|c| (lon - c).abs() < 0.36)
    };
    let stray: Vec<_> = cells.iter().copied().filter(|c| !on_cut(*c)).collect();
    assert_eq!(stray, Vec::<(f64, f64)>::new());
    for cut in [-100.0, -40.0, -20.0, 80.0] {
        assert!(
            cells.iter().any(|(lon, _)| (lon - cut).abs() < 0.36),
            "{cut}"
        );
    }
    // Worst at the Mollweide pole cusp (89.5° N, 6.26 km); a 250 m view needs
    // a finer table over its window.
    assert!(
        lut.max_error > 1_000.0 && lut.max_error < 6_500.0,
        "{}",
        lut.max_error
    );
}

#[test]
fn smooth_projections_blend_everywhere() {
    // A Sentinel-2 tile (T36UUA, 10 m) and NSIDC's 25 km sea-ice grid.
    let utm_x = [300_000.0, 409_800.0];
    let utm_y = [5_490_240.0, 5_600_040.0];
    let (bounds, utm) = table(UTM36N, utm_x, utm_y, SourceLut::NODES);
    assert!(bounds.lon[0] > 30.0 && bounds.lon[1] < 32.0, "{bounds:?}");
    assert!(bounds.lat[0] > 49.4 && bounds.lat[1] < 50.7, "{bounds:?}");
    assert!(utm.nearest.iter().all(|f| *f == 0));
    assert!(utm.max_error < 0.01, "{}", utm.max_error);
    let polar_x = [-3_850_000.0, 3_750_000.0];
    let polar_y = [-5_350_000.0, 5_850_000.0];
    let (bounds, polar) = table(NSIDC_NORTH, polar_x, polar_y, SourceLut::NODES);
    assert_eq!((bounds.lon, bounds.lat[1]), ([-180.0, 180.0], 90.0));
    assert!(bounds.lat[0] > 29.0 && bounds.lat[0] < 31.0, "{bounds:?}");
    assert!(polar.nearest.iter().all(|f| *f == 0));
    assert!(polar.max_error < 40.0, "{}", polar.max_error);
    let (bounds, lonlat) = table(LONLAT, [-180.0, 180.0], [-90.0, 90.0], [256, 128]);
    assert_eq!((bounds.lon, bounds.lat), ([-180.0, 180.0], [-90.0, 90.0]));
    assert!(lonlat.max_error < 1e-9, "{}", lonlat.max_error);
}

#[test]
fn nodes_outside_the_domain_are_nan_and_their_cells_unblended() {
    // Orthographic: the far hemisphere has no x/y.
    let ortho = "+proj=ortho +lat_0=0 +lon_0=0 +ellps=WGS84";
    let p = projection(ortho);
    let globe = GeoBounds {
        lon: [-180.0, 180.0],
        lat: [-90.0, 90.0],
    };
    // Nodes 12° apart (none on the ±90° limb); row 15 is the equator.
    let n = 31;
    let lut = SourceLut::build(&p, globe, n, n).unwrap_or_else(|| panic!("no table"));
    let lon = |i: usize| -180.0 + 12.0 * i as f64;
    let nan: Vec<bool> = (0..n).map(|i| lut.xy[15 * n + i][0].is_nan()).collect();
    let far: Vec<bool> = (0..n).map(|i| lon(i).abs() > 90.0).collect();
    assert_eq!(nan, far);
    // Cells between the equator and 12° S: unblended where a corner is NaN, blended
    // well inside the near hemisphere.
    for i in 0..n - 1 {
        let cell = lut.nearest[15 * (n - 1) + i];
        if lon(i) < -90.0 || lon(i + 1) > 90.0 {
            assert_eq!(cell, 1, "{}", lon(i));
        } else if lon(i) >= -60.0 && lon(i + 1) <= 60.0 {
            assert_eq!(cell, 0, "{}", lon(i));
        }
    }
    assert!(SourceLut::build(&p, globe, 1, 5).is_none());
    assert_eq!(GeoBounds::of_extent(&p, [1e8, 2e8], [1e8, 2e8]), None);
}

#[test]
fn asymmetric_polar_extent_reaches_the_pole() {
    let polar = projection(NSIDC_NORTH);
    // Asymmetric box around the North Pole (0, 0) where no 65x65 sample lands on the pole.
    let bounds = GeoBounds::of_extent(
        &polar,
        [-1_000_000.0, 1_100_000.0],
        [-1_000_000.0, 1_100_000.0],
    )
    .unwrap_or_else(|| panic!("no bounds"));
    assert_eq!(bounds.lat[1], 90.0);
    assert_eq!(bounds.lon, [-180.0, 180.0]);
    // Cropped Goode lobe around the -60° Antarctic pole (not at lon = 0); start y
    // below the pole so no 65x65 sample row lands on it.
    let igh = projection(IGH);
    let (px, py) = igh
        .forward(-60.0, -90.0)
        .unwrap_or_else(|| panic!("no south pole"));
    let bounds = GeoBounds::of_extent(
        &igh,
        [px - 500_000.0, px + 600_000.0],
        [py - 310_000.0, py + 500_000.0],
    )
    .unwrap_or_else(|| panic!("no igh polar bounds"));
    assert_eq!(bounds.lat[0], -90.0);
}
