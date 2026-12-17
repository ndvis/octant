//! Coastlines projected on the CPU: seams, the far side, interruptions.

use super::{expand_coastline_line_list, project_line_list};
use crate::data::crs::projection::Projection;

fn projection(proj4: &str) -> Projection {
    Projection::from_proj4(proj4).unwrap_or_else(|| panic!("no projection {proj4}"))
}

/// A polyline along latitude `lat` through longitudes `lons`.
fn along(lat: f32, lons: impl Iterator<Item = f32>) -> Vec<f32> {
    lons.flat_map(|lon| [lon, lat]).collect()
}

#[test]
fn no_segment_crosses_robinsons_seam() {
    let robin = projection("+proj=robin +datum=WGS84 +units=m +no_defs");
    let half = robin.forward(180.0, 0.0).map_or(0.0, |p| p.0);
    // Eastwards across the antimeridian (162..198), and westwards at 40°S.
    let east = |k: usize| 162.0 + 5.0 * k as f32;
    let mut stream = along(
        10.0,
        (0..8).map(|k| east(k) - if east(k) > 180.0 { 360.0 } else { 0.0 }),
    );
    stream.extend([f32::NAN, f32::NAN]);
    stream.extend(along(-40.0, [-175.0, 175.0, 165.0].into_iter()));
    let degrees = expand_coastline_line_list(&stream);
    let line = project_line_list(&degrees, |lon, lat| robin.forward(lon, lat), half);
    let (segments, _) = line.as_chunks::<4>();
    // 7 + 1 split, then 2 + 1 split.
    assert_eq!(segments.len(), 11, "{segments:?}");
    for &[x0, _, x1, _] in segments {
        assert!((x1 - x0).abs() < half as f32 / 2.0, "{x0} → {x1}");
    }
    // The crossings end at the seam (its x at their latitude), on both sides.
    let seam = |lat: f64| robin.forward(180.0, lat).map_or(0.0, |p| p.0) as f32;
    let (n10, s40) = (seam(10.0), seam(-40.0));
    let at_seam = |x: f32| [n10, s40].iter().any(|s| (x.abs() - s).abs() < 1.0);
    let ends = segments
        .iter()
        .flat_map(|s| [s[0], s[2]])
        .filter(|&x| at_seam(x))
        .count();
    assert_eq!(ends, 4);
}

#[test]
fn the_far_side_of_an_orthographic_globe_is_dropped() {
    let ortho = projection("+proj=ortho +lat_0=0 +lon_0=0 +datum=WGS84 +units=m +no_defs");
    let equator = along(0.0, (0..36).map(|k| -175.0 + 10.0 * k as f32));
    let degrees = expand_coastline_line_list(&equator);
    let line = project_line_list(&degrees, |lon, lat| ortho.forward(lon, lat), f64::INFINITY);
    let (segments, _) = line.as_chunks::<4>();
    // -85..85: 18 points on the near side, 17 segments between them.
    assert_eq!(segments.len(), 17, "{segments:?}");
    let r = 6_378_137.0_f32;
    assert!(
        segments.iter().flatten().all(|v| v.abs() <= r),
        "{segments:?}"
    );
}

#[test]
fn goodes_interruption_cuts_a_line_at_both_lobe_edges() {
    let igh = projection("+proj=igh +datum=WGS84 +units=m +no_defs");
    let x = |lon: f64| igh.forward(lon, 70.0).map_or(f64::NAN, |p| p.0);
    // Greenland's latitude, across the northern interruption at 40°W.
    let (west, east) = (x(-40.0 - 1e-9), x(-40.0 + 1e-9));
    assert!((east - west).abs() > 1e5, "no gap: {west} {east}");
    let degrees = expand_coastline_line_list(&along(70.0, [-41.0, -39.0].into_iter()));
    let line = project_line_list(&degrees, |lon, lat| igh.forward(lon, lat), f64::INFINITY);
    let (segments, _) = line.as_chunks::<4>();
    let middle = (west + east) / 2.0;
    for &[x0, _, x1, _] in segments {
        let (lo, hi) = (f64::from(x0.min(x1)), f64::from(x0.max(x1)));
        assert!(
            !(lo < middle && middle < hi),
            "bridges the gap: {x0} → {x1}"
        );
    }
    // Each side is drawn to within 0.002° of its lobe's edge.
    let tolerance = (x(-40.002) - west).abs();
    let reaches = |edge: f64| {
        let ends = segments.iter().flat_map(|s| [s[0], s[2]]);
        ends.map(f64::from).any(|e| (e - edge).abs() < tolerance)
    };
    assert!(reaches(west) && reaches(east), "{segments:?}");
}
