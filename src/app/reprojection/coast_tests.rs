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

/// A seam away from the antimeridian, which the degrees do not split, is cut
/// with both sides reaching it, with no length limit (Native) and with half the
/// world's (a typed display, where the crossing is also too long), and long
/// segments that cross no seam are kept whole.
#[test]
fn a_shifted_seam_is_cut_up_to_it_and_long_segments_kept() {
    let robin = projection("+proj=robin +lon_0=150 +datum=WGS84 +units=m +no_defs");
    let half = robin.forward(-30.0, 0.0).map_or(0.0, |p| p.0.abs());
    // Across the seam at -30°, then a long segment (40°) far from it.
    let mut stream = along(10.0, [-40.0, -20.0].into_iter());
    stream.extend([f32::NAN, f32::NAN]);
    stream.extend(along(10.0, [100.0, 140.0].into_iter()));
    let degrees = expand_coastline_line_list(&stream);
    let seam = robin.forward(-29.999, 10.0).map_or(0.0, |p| p.0.abs()) as f32;
    let x = |lon: f64| robin.forward(lon, 10.0).map_or(0.0, |p| p.0) as f32;
    for max_jump in [f64::INFINITY, half] {
        let line = project_line_list(&degrees, |lon, lat| robin.forward(lon, lat), max_jump);
        let (segments, _) = line.as_chunks::<4>();
        for &[x0, _, x1, _] in segments {
            assert!((x1 - x0).abs() < half as f32, "{x0} → {x1}");
        }
        // Both sides of the crossing reach the seam at 10°N (within 0.1% of its x).
        let xs = || segments.iter().flat_map(|s| [s[0], s[2]]);
        let reach = |x: f32| (x.abs() - seam).abs() < 1e-3 * seam;
        assert!(
            xs().any(|x| x > 0.0 && reach(x)) && xs().any(|x| x < 0.0 && reach(x)),
            "{max_jump}: {segments:?}"
        );
        // The long segment, whole.
        let whole = |s: &[f32; 4]| (s[0] - x(100.0)).abs() < 1.0 && (s[2] - x(140.0)).abs() < 1.0;
        assert!(segments.iter().any(whole), "{max_jump}: {segments:?}");
    }
}

/// The shader cuts GPU-projected coastlines at the same tear share.
#[test]
fn the_shader_tears_at_the_same_share() {
    let wgsl = include_str!("../../plots/shaders/coastline.wgsl");
    let share = wgsl
        .split("const COAST_TEAR: f32 = ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .and_then(|v| v.parse::<f64>().ok());
    assert_eq!(share, Some(super::TEAR));
}

/// Under Native, a coastline segment longer than the plotted data (here 40° of
/// latitude 10 over a 4000 km box) is projected whole into its CRS: the data's
/// box sets no length cut.
#[test]
fn native_coastlines_keep_segments_longer_than_the_data() {
    use crate::app::reprojection::DisplayProjection;
    use crate::plots::PlotType;
    let mut app = crate::app::test_support::projected_app(crate::data::crs::CrsRef::Epsg(3857));
    app.geo.display_projection = DisplayProjection::Native;
    app.sync_display_coastlines(PlotType::Heatmap);
    let degrees = expand_coastline_line_list(&along(10.0, [-10.0, 30.0].into_iter()));
    let line = app.project_coastlines(&degrees);
    let merc = projection("+proj=merc +a=6378137 +b=6378137 +units=m +no_defs");
    let x = |lon: f64| merc.forward(lon, 10.0).map_or(f64::NAN, |p| p.0) as f32;
    let y = merc.forward(0.0, 10.0).map_or(f64::NAN, |p| p.1) as f32;
    let near = |a: f32, b: f32| (a - b).abs() < 1.0;
    let whole = line.as_deref().is_some_and(|l| {
        l.len() == 4 && near(l[0], x(-10.0)) && near(l[1], y) && near(l[2], x(30.0))
    });
    assert!(whole, "{line:?}");
}
