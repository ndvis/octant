//! The GPU display projections' CPU mirror against PROJ, and `display.wgsl`
//! against the mirror.

use super::display_projection::{GpuDisplay as G, robin};

/// PROJ 9.8.1's values (proj4rs's test suite): a display, the equatorial
/// radius, lon/lat in degrees from the central meridian, x/y in metres (Equal
/// Earth on WGS 84, `+proj=eqearth +ellps=WGS84`).
type ProjValue = (G, f64, (f64, f64), (f64, f64));

const PROJ_VALUES: [ProjValue; 8] = [
    (
        G::EqualEarth,
        6_378_137.0,
        (150.0, -30.0),
        (13_448_009.907913297, -3_764_325.426892128),
    ),
    (
        G::EqualEarth,
        6_378_137.0,
        (179.0, 89.0),
        (10_164_195.230873333, 8_391_009.94247709),
    ),
    (
        G::Robinson,
        6_370_997.0,
        (150.0, -30.0),
        (13_589_436.628231298, -3_204_965.794434718),
    ),
    (
        G::Robinson,
        6_370_997.0,
        (-100.0, 60.0),
        (-7_536_475.401958603, 6_328_945.808890665),
    ),
    (
        G::Robinson,
        6_370_997.0,
        (179.0, 89.0),
        (9_109_195.514557514, 8_584_445.796890883),
    ),
    (
        G::Robinson,
        6_370_997.0,
        (20.0, -90.0),
        (1_004_485.83992909, -8_615_499.243_1),
    ),
    (
        G::Mollweide,
        6_378_137.0,
        (2.0, 1.0),
        (200_426.67539284358, 123_642.46137843542),
    ),
    (
        G::Mollweide,
        6_378_137.0,
        (-2.0, -1.0),
        (-200_426.67539284358, -123_642.46137843542),
    ),
];

#[test]
fn the_mirror_matches_proj() {
    for (d, r, (lon, lat), (x, y)) in PROJ_VALUES {
        let got = d
            .forward(lon, lat)
            .unwrap_or_else(|| panic!("{d:?} no forward"));
        let (gx, gy) = (got.0 * r, got.1 * r);
        assert!(
            (gx - x).abs() < 1e-3 && (gy - y).abs() < 1e-3,
            "{d:?} {lon},{lat}: {gx},{gy}"
        );
        let back = d
            .inverse(x / r, y / r)
            .unwrap_or_else(|| panic!("{d:?} no inverse"));
        // Robinson's inverse is approximate near table nodes, as in PROJ;
        // Equal Earth's authalic series stops at e^6 (about 1 mm).
        let tol = match d {
            G::Robinson => 1e-4,
            G::EqualEarth => 1e-7,
            G::Mollweide | G::Orthographic { .. } => 1e-9,
        };
        assert!(
            (back.0 - lon).abs() < tol && (back.1 - lat).abs() < tol,
            "{d:?} {back:?}"
        );
    }
}

#[test]
fn equal_earths_constants_are_wgs84s() {
    use super::display_projection::eqearth::{C, E, ES, QP, RQDA, q};
    let f = 1.0 / 298.257_223_563;
    let es = f * (2.0 - f);
    assert!((ES - es).abs() < 1e-18 && (E - es.sqrt()).abs() < 1e-17);
    assert!((QP - q(1.0)).abs() < 1e-15 && (RQDA - (QP / 2.0).sqrt()).abs() < 1e-15);
    let series = [
        es / 3.0 + 31.0 * es * es / 180.0 + 517.0 * es.powi(3) / 5040.0,
        23.0 * es * es / 360.0 + 251.0 * es.powi(3) / 3780.0,
        761.0 * es.powi(3) / 45360.0,
    ];
    assert!(
        C.iter().zip(series).all(|(c, s)| (c - s).abs() < 1e-18),
        "{C:?}"
    );
}

#[test]
fn each_inverse_refuses_points_off_its_world() {
    for d in [G::EqualEarth, G::Robinson, G::Mollweide] {
        let (east, _) = d.forward(180.0, 0.0).unwrap_or_default();
        let (_, north) = d.forward(0.0, 90.0).unwrap_or_default();
        // The corner of the box around the world, and just past its east end.
        assert_eq!(d.inverse(east, north), None, "{d:?} corner");
        assert_eq!(d.inverse(east * 1.01, 0.0), None, "{d:?} east");
        assert_eq!(d.inverse(0.0, north * 1.01), None, "{d:?} north");
        let edge = d.inverse(east * 0.999, 0.0).map(|p| p.0);
        assert!(
            edge.is_some_and(|lon| (lon - 179.82).abs() < 0.01),
            "{d:?} {edge:?}"
        );
    }
}

#[test]
fn each_round_trips_near_the_poles() {
    // Mollweide's Newton once stopped short there: 89.99° drawn 4x too wide.
    for d in [G::EqualEarth, G::Robinson, G::Mollweide] {
        for lat in [89.0, 89.9, 89.99, 89.999, -89.99] {
            let (x, y) = d
                .forward(150.0, lat)
                .unwrap_or_else(|| panic!("{d:?} {lat}: no forward"));
            let back = d.inverse(x, y);
            let near =
                back.is_some_and(|(lo, la)| (lo - 150.0).abs() < 1e-6 && (la - lat).abs() < 1e-9);
            assert!(near, "{d:?} {lat}: {back:?}");
        }
    }
}

#[test]
fn the_shader_holds_the_mirrors_robinson_table() {
    let wgsl = include_str!("shaders/common/display.wgsl");
    for (name, table) in [("ROBIN_X", &robin::X), ("ROBIN_Y", &robin::Y)] {
        let start = wgsl.find(&format!("const {name}")).unwrap_or(0);
        let rows: Vec<[f32; 4]> = wgsl[start..]
            .split("vec4<f32>(")
            .skip(1)
            .take(19)
            .map(|row| {
                let nums = row.split(')').next().unwrap_or("");
                let v: Vec<f32> = nums
                    .split(',')
                    .filter_map(|n| n.trim().parse().ok())
                    .collect();
                [0, 1, 2, 3].map(|k| v.get(k).copied().unwrap_or(f32::NAN))
            })
            .collect();
        assert_eq!(rows.as_slice(), table.as_slice(), "{name}");
    }
}

/// `display.wgsl` evaluated over a grid of points, forward and inverse, as
/// the mirror computes them (f32 on the GPU). Skipped without a GPU.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_shader_draws_what_the_mirror_computes() {
    let Some((device, queue)) = super::test_gpu::device() else {
        eprintln!("SKIPPED the_shader_draws_what_the_mirror_computes: no GPU device");
        return;
    };
    let lon_lat: Vec<[f32; 2]> = (0..19)
        .flat_map(|j| (0..13).map(move |i| [-180.0 + 30.0 * i as f32, -89.0 + 9.888 * j as f32]))
        .collect();
    // Near the poles only the forward is checked: f32's asin near 1 leaves
    // any inverse there off by more than the tolerance.
    let polar = [[179.0, 89.9], [179.0, 89.99], [-120.0, -89.999]];
    let checked = lon_lat.len();
    for d in [G::EqualEarth, G::Robinson, G::Mollweide] {
        let input: Vec<f32> = (lon_lat.iter().chain(&polar))
            .flat_map(|&[lon, lat]| {
                let (x, y) = d
                    .forward(f64::from(lon), f64::from(lat))
                    .unwrap_or_default();
                [lon.to_radians(), lat.to_radians(), x as f32, y as f32]
            })
            .collect();
        let out = super::display_projection_gpu::run(&device, &queue, d.kind(), d.centre(), &input);
        let half_world = d.forward(180.0, 0.0).map_or(0.0, |(x, _)| x as f32);
        for (k, (o, i)) in out.chunks(7).zip(input.chunks(4)).enumerate() {
            let [fx, fy, fok, lon, lat, iok, hw] =
                [0, 1, 2, 3, 4, 5, 6].map(|n| o.get(n).copied().unwrap_or(f32::NAN));
            let near = |a: f32, b: f32| (a - b).abs() < 2e-4;
            assert!(
                fok == 1.0 && near(fx, i[2]) && near(fy, i[3]),
                "{d:?} forward {k}: {o:?} vs {i:?}"
            );
            assert!(
                near(hw, half_world),
                "{d:?} half world {hw} vs {half_world}"
            );
            if k >= checked {
                continue;
            }
            // Longitudes at ±180 may come back on either side, and a point on
            // the outline in or out of the world: f32 near the poles puts the
            // longitude ~1e-4 past π on some GPUs (Windows CI).
            let edge = near(i[0].abs(), std::f32::consts::PI);
            if edge && iok == 0.0 {
                continue;
            }
            let lon_ok = near(lon, i[0]) || (edge && near(lon.abs(), std::f32::consts::PI));
            assert!(
                iok == 1.0 && lon_ok && near(lat, i[1]),
                "{d:?} inverse {k}: {o:?} vs {i:?}"
            );
        }
    }
}
