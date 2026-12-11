//! Unit tests for compass eligibility, axis checks, and heading math.

use std::f32::consts::{FRAC_PI_2, PI};

use super::eligibility::{crs_is_north_up, has_horizontal_axes, wkt_is_north_up};
use super::{bearing_degrees, compass_state, plot_supports_compass};
use crate::data::crs::CrsRef;
use crate::data::metadata::VariableInfo;
use crate::plots::PlotType;

fn variable(dims: &[&str], crs: Option<CrsRef>) -> VariableInfo {
    VariableInfo {
        name: "var".into(),
        data_type: "f32".into(),
        shape: vec![10; dims.len()],
        dimension_names: dims.iter().map(|s| (*s).into()).collect(),
        crs,
        ..Default::default()
    }
}

#[test]
fn supported_plot_types_include_maps_sphere_and_points_not_line() {
    assert!(plot_supports_compass(PlotType::Heatmap));
    assert!(plot_supports_compass(PlotType::Surface));
    assert!(plot_supports_compass(PlotType::Sphere));
    assert!(plot_supports_compass(PlotType::Points));
    assert!(!plot_supports_compass(PlotType::Line));
    assert!(!plot_supports_compass(PlotType::Volume));
    assert!(!plot_supports_compass(PlotType::PointCloud));
}

#[test]
fn horizontal_axis_check_accepts_geographic_and_projected_names() {
    let lon_lat = variable(&["time", "lat", "lon"], Some(CrsRef::Geographic));
    assert!(has_horizontal_axes(&lon_lat, 2, 1));
    assert!(!has_horizontal_axes(&lon_lat, 0, 1));
    assert!(!has_horizontal_axes(&lon_lat, 2, 0));

    let xy = variable(&["band", "y", "x"], Some(CrsRef::Epsg(32632)));
    assert!(has_horizontal_axes(&xy, 2, 1));
    assert!(!has_horizontal_axes(&xy, 0, 1));

    let en = variable(&["northing", "easting"], Some(CrsRef::Epsg(25832)));
    assert!(has_horizontal_axes(&en, 1, 0));
    assert!(!has_horizontal_axes(&en, 0, 1));

    let mut affine_dims = variable(&["dim_0", "DIM_1"], Some(CrsRef::Epsg(32632)));
    assert!(!has_horizontal_axes(&affine_dims, 1, 0));
    affine_dims.affine = Some(crate::data::coordinates::affine::GridAffine {
        transform: [10.0, 0.0, 0.0, 0.0, -10.0, 0.0],
        x: 1,
        y: 0,
        node: false,
    });
    assert!(has_horizontal_axes(&affine_dims, 1, 0));

    let rotated = variable(&["rlat", "rlon"], Some(CrsRef::Geographic));
    assert!(!has_horizontal_axes(&rotated, 1, 0));
}

#[test]
fn crs_north_up_accepts_geographic_mercator_utm_and_rejects_polar_or_conic() {
    assert!(crs_is_north_up(&CrsRef::Geographic));
    assert!(crs_is_north_up(&CrsRef::Epsg(4326)));
    assert!(crs_is_north_up(&CrsRef::Epsg(3857)));
    assert!(crs_is_north_up(&CrsRef::Epsg(32632)));
    // Polar stereographic (NSIDC Arctic/Antarctic) and Lambert conic are not north-up.
    assert!(!crs_is_north_up(&CrsRef::Epsg(3413)));
    assert!(!crs_is_north_up(&CrsRef::Epsg(3031)));
    assert!(!crs_is_north_up(&CrsRef::Proj4(
        "+proj=lcc +lat_1=38.5 +lat_2=38.5 +lat_0=38.5 +lon_0=-97.5 +datum=WGS84 +units=m +no_defs"
            .into()
    )));
    assert!(!crs_is_north_up(&CrsRef::Proj4(
        "+proj=stere +lat_0=90 +lat_ts=70 +lon_0=-45 +datum=WGS84 +units=m +no_defs".into()
    )));

    assert!(wkt_is_north_up(
        "PROJCS[\"WGS 84 / UTM zone 32N\",PROJECTION[\"Transverse_Mercator\"]]"
    ));
    assert!(!wkt_is_north_up(
        "PROJCS[\"WGS 84 / NSIDC Sea Ice Polar Stereographic North\",PROJECTION[\"Polar_Stereographic\"]]"
    ));
    assert!(!wkt_is_north_up(
        "PROJCS[\"Lambert\",PROJECTION[\"Lambert_Conformal_Conic_2SP\"]]"
    ));
}

#[test]
fn bearing_and_north_angle_match_orbit_camera_yaw() {
    let north = compass_state(PlotType::Points, 0.0);
    assert_eq!(north.bearing_deg, 0);
    assert!((north.north_angle - 0.0).abs() < 1e-6);
    assert!(north.interactive);

    // Camera rotated +90° (at West, looking East): North points left (-π/2).
    let east = compass_state(PlotType::Surface, FRAC_PI_2);
    assert_eq!(east.bearing_deg, 90);
    assert!((east.north_angle + FRAC_PI_2).abs() < 1e-6);
    assert!(east.interactive);

    // Camera rotated 180° (at North, looking South): North points down.
    let south = compass_state(PlotType::Points, PI);
    assert_eq!(south.bearing_deg, 180);

    // Camera rotated -90° (at East, looking West): North points right (+π/2).
    let west = compass_state(PlotType::Points, -FRAC_PI_2);
    assert_eq!(west.bearing_deg, 270);
    assert!((west.north_angle - FRAC_PI_2).abs() < 1e-6);
}

#[test]
fn heatmap_and_sphere_keep_north_up_and_non_interactive() {
    for plot in [PlotType::Heatmap, PlotType::Sphere] {
        let s = compass_state(plot, 1.23);
        assert_eq!(s.north_angle, 0.0);
        assert_eq!(s.bearing_deg, 0);
        assert!(!s.interactive);
    }
}

#[test]
fn bearing_wraps_cleanly_at_360() {
    assert_eq!(bearing_degrees(0.0), 0);
    assert_eq!(bearing_degrees(2.0 * PI), 0);
    assert_eq!(bearing_degrees(-2.0 * PI), 0);
    assert_eq!(bearing_degrees(1e-5), 0);
}

#[test]
fn dial_rect_clamps_dragged_position_and_places_corner_controls() {
    let canvas = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 300.0));
    let default_dial = super::dial_rect(canvas, None).expect("default dial");
    assert!(default_dial.center().x > canvas.center().x);
    assert!(default_dial.center().y < canvas.center().y);

    // Dragging past the top-left corner clamps so controls stay inside canvas.
    let clamped = super::dial_rect(canvas, Some(egui::pos2(0.0, 0.0))).expect("clamped dial");
    let controls = super::controls::controls_rect(clamped);
    assert!(canvas.contains_rect(controls));

    let grip = super::controls::grip_rect(controls);
    let hide = super::controls::hide_rect(controls);
    assert_eq!(grip.min, controls.min);
    assert_eq!(hide.max, controls.max);
    assert!(!grip.intersects(hide));
}

#[test]
fn pointer_angle_and_wrap_pi_track_clockwise_wheel_drag() {
    let c = egui::pos2(100.0, 100.0);
    // Too close to center returns None.
    assert!(super::controls::pointer_angle(c, c).is_none());
    // Up = 0, Right = +π/2, Down = π, Left = -π/2.
    let up = super::controls::pointer_angle(egui::pos2(100.0, 80.0), c).expect("up");
    let right = super::controls::pointer_angle(egui::pos2(120.0, 100.0), c).expect("right");
    let left = super::controls::pointer_angle(egui::pos2(80.0, 100.0), c).expect("left");
    assert!(up.abs() < 1e-6);
    assert!((right - FRAC_PI_2).abs() < 1e-6);
    assert!((left + FRAC_PI_2).abs() < 1e-6);

    // Crossing the ±π seam wraps to the shortest signed delta.
    let seam = super::controls::wrap_pi((PI - 0.1) - (-PI + 0.1));
    assert!((seam + 0.2).abs() < 1e-5);
}
