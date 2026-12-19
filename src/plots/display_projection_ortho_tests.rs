//! The orthographic display: the mirror against proj4rs, its far side, and
//! `display.wgsl` against the mirror.

use super::display_projection::GpuDisplay;
use crate::data::crs::projection::Projection;

const R: f64 = 6_378_137.0;
const CENTRES: [(f64, f64); 3] = [(-100.0, 40.0), (150.0, -60.0), (0.0, 90.0)];

/// Points around `centre`, all on its near side.
fn near(centre: (f64, f64)) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for dlat in [-50.0, -20.0, 0.0, 30.0, 45.0] {
        for dlon in [-60.0, -10.0, 0.0, 25.0, 70.0] {
            let lat = (centre.1 + dlat).clamp(-89.0, 89.0);
            let lon = (centre.0 + dlon + 180.0).rem_euclid(360.0) - 180.0;
            let d = GpuDisplay::Orthographic {
                lon0: centre.0,
                lat0: centre.1,
            };
            if d.forward(lon, lat).is_some() {
                out.push((lon, lat));
            }
        }
    }
    out
}

#[test]
fn the_mirror_matches_proj4rs_and_comes_back() {
    for (lon0, lat0) in CENTRES {
        let d = GpuDisplay::Orthographic { lon0, lat0 };
        let proj4 = format!("+proj=ortho +lat_0={lat0} +lon_0={lon0} +R={R} +units=m +no_defs");
        let Some(p) = Projection::from_proj4(&proj4) else {
            panic!("proj4rs refused {proj4}");
        };
        for (lon, lat) in near((lon0, lat0)) {
            let Some(((x, y), (px, py))) = d.forward(lon, lat).zip(p.forward(lon, lat)) else {
                panic!("{lon},{lat} has no x/y around {lon0},{lat0}");
            };
            assert!(
                (x * R - px).abs() < 1e-3 && (y * R - py).abs() < 1e-3,
                "{lon},{lat}"
            );
            let back = d.inverse(x, y).unwrap_or((f64::NAN, f64::NAN));
            let dlon = ((back.0 - lon + 540.0).rem_euclid(360.0) - 180.0).abs();
            // Longitude means nothing at a pole.
            let lon_ok = dlon < 1e-9 || lat.abs() > 89.999;
            assert!(
                lon_ok && (back.1 - lat).abs() < 1e-9,
                "{lon},{lat}: {back:?}"
            );
        }
    }
}

#[test]
fn the_far_side_and_past_the_limb_have_nothing() {
    let d = GpuDisplay::Orthographic {
        lon0: 10.0,
        lat0: 20.0,
    };
    assert_eq!(d.forward(-170.0, -20.0), None);
    assert_eq!(d.inverse(0.8, 0.8), None);
    assert_eq!(d.inverse(0.0, 0.0), Some((10.0, 20.0)));
    let (x, y) = d.forward(100.0, 0.0).unwrap_or_default();
    assert!(x.hypot(y) <= 1.0 && x > 0.9, "{x},{y}");
}

/// `display.wgsl`'s kind 4 against the mirror (f32 on the GPU). Skipped without a GPU.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_shader_turns_the_globe_as_the_mirror_does() {
    let Some((device, queue)) = super::test_gpu::device() else {
        eprintln!("SKIPPED the_shader_turns_the_globe_as_the_mirror_does: no GPU device");
        return;
    };
    for (lon0, lat0) in CENTRES {
        let d = GpuDisplay::Orthographic { lon0, lat0 };
        let points = near((lon0, lat0));
        let input: Vec<f32> = points
            .iter()
            .flat_map(|&(lon, lat)| {
                let (x, y) = d.forward(lon, lat).unwrap_or_default();
                [lon.to_radians(), lat.to_radians(), x, y].map(|v| v as f32)
            })
            .collect();
        let out = super::display_projection_gpu::run(&device, &queue, d.kind(), d.centre(), &input);
        for (o, i) in out.chunks(7).zip(input.chunks(4)) {
            let near = |a: f32, b: f32| (a - b).abs() < 2e-4;
            let wrap = |a: f32, b: f32| {
                let tau = std::f32::consts::TAU;
                near(
                    (a - b + 3.0 * std::f32::consts::PI).rem_euclid(tau),
                    std::f32::consts::PI,
                )
            };
            let pole = i[1].abs() > std::f32::consts::FRAC_PI_2 - 1e-4;
            assert!(
                o[2] == 1.0 && near(o[0], i[2]) && near(o[1], i[3]),
                "{d:?} forward {o:?} {i:?}"
            );
            assert!(
                o[5] == 1.0 && (pole || wrap(o[3], i[0])) && near(o[4], i[1]),
                "{d:?} inverse {o:?} {i:?}"
            );
        }
    }
}

#[test]
fn the_globe_takes_longitudes_past_180_and_refuses_nan() {
    let d = GpuDisplay::Orthographic {
        lon0: 160.0,
        lat0: 0.0,
    };
    let past = d.forward(190.0, 10.0).unwrap_or_default();
    let wrapped = d.forward(-170.0, 10.0).unwrap_or_default();
    let gap = (past.0 - wrapped.0).hypot(past.1 - wrapped.1);
    assert!(past.0 > 0.4 && gap < 1e-12, "{past:?} {wrapped:?}");
    assert_eq!(GpuDisplay::Robinson.forward(190.0, 10.0), None);
    assert_eq!(d.inverse(f64::NAN, f64::NAN), None);
    assert_eq!(d.forward(f64::NAN, 0.0), None);
}
