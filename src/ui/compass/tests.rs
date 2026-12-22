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
fn heatmap_keeps_north_up_and_non_interactive_while_sphere_is_interactive() {
    let h = compass_state(PlotType::Heatmap, 1.23);
    assert_eq!(h.north_angle, 0.0);
    assert_eq!(h.bearing_deg, 0);
    assert!(!h.interactive);

    let s = compass_state(PlotType::Sphere, FRAC_PI_2);
    assert_eq!(s.bearing_deg, 90);
    assert!((s.north_angle + FRAC_PI_2).abs() < 1e-6);
    assert!(s.interactive);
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

#[test]
fn clicking_sphere_compass_resets_heading_and_preserves_tilt() {
    let ctx = egui::Context::default();
    let canvas = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 300.0));
    let dial = super::dial_rect(canvas, None).expect("default dial");
    let center = dial.center();

    let mut app = crate::app::OctantApp::default();
    let meta = crate::data::metadata::DatasetMetadata {
        variables: vec![variable(&["lat", "lon"], Some(CrsRef::Geographic))],
        ..Default::default()
    };
    let dims = vec![
        crate::app::DimConfig {
            spatial: crate::app::SpatialRole::Y,
            ..Default::default()
        },
        crate::app::DimConfig {
            spatial: crate::app::SpatialRole::X,
            ..Default::default()
        },
    ];
    app.selected.metadata = Some(meta.clone());
    app.selected.plot_type = PlotType::Sphere;
    app.selected.dim_config = dims.clone();
    app.layers.base.selection_mut().metadata = Some(meta);
    app.layers.base.selection_mut().plot_type = PlotType::Sphere;
    app.layers.base.selection_mut().dim_config = dims;
    *app.ui.layout.compass_shown_mut(PlotType::Sphere) = true;
    assert!(
        super::compass_visible(&app, PlotType::Sphere),
        "test fixture must have a visible sphere compass"
    );

    app.view.nav.sphere_rotation_x = 0.4;
    app.view.nav.sphere_rotation_y = 1.2;
    app.view.nav.sphere_heading = 5.4; // wraps via TAU toward 0
    app.view.nav.sphere_tilt = 0.7;

    let run_frame = |app: &mut crate::app::OctantApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(canvas),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            // Render the Sphere Heading/Tilt sliders before the canvas (as
            // show_chrome does when Settings is open) to guard against
            // SliderClamping::Always cancelling active tweens on rounding.
            egui::Panel::left("test_settings").show(ui, |ui| {
                crate::ui::settings::sphere_tilt_row(app, ui);
            });
            egui::CentralPanel::default().show(ui, |ui| {
                let canvas_resp =
                    ui.interact(canvas, egui::Id::unique("test_canvas"), egui::Sense::drag());
                if !super::interact(app, ui, &canvas_resp, canvas, PlotType::Sphere) {
                    crate::app::canvas::handle_canvas_interactions(
                        app,
                        ui,
                        &canvas_resp,
                        canvas,
                        PlotType::Sphere,
                    );
                } else {
                    app.view.nav.motion.cancel();
                }
                super::draw_compass(app, ui, &canvas_resp, canvas, PlotType::Sphere);
            });
        });
        out.textures_delta.clear();
        out
    };

    // Two warm-up frames so egui's Area finishes its initial sizing pass.
    let _ = run_frame(&mut app, vec![egui::Event::PointerMoved(center)]);
    let _ = run_frame(&mut app, vec![egui::Event::PointerMoved(center)]);
    // Drag the compass dial from top to right to rotate sphere_heading.
    let top = egui::pos2(center.x, center.y - 12.0);
    let right = egui::pos2(center.x + 12.0, center.y);
    app.view.nav.sphere_heading = 0.0;
    let _ = run_frame(
        &mut app,
        vec![
            egui::Event::PointerMoved(top),
            egui::Event::PointerButton {
                pos: top,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = run_frame(&mut app, vec![egui::Event::PointerMoved(right)]);
    let _ = run_frame(
        &mut app,
        vec![
            egui::Event::PointerMoved(right),
            egui::Event::PointerButton {
                pos: right,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    assert!(
        app.view.nav.sphere_heading.abs() > 0.1,
        "dragging sphere compass should change sphere_heading"
    );

    // Now click the dial -> resets heading to 0 while preserving tilt.
    let _ = run_frame(
        &mut app,
        vec![
            egui::Event::PointerMoved(center),
            egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    // Primary release on dial -> click fires tween and requests repaint.
    let out = run_frame(
        &mut app,
        vec![
            egui::Event::PointerMoved(center),
            egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );

    assert!(
        app.view.nav.motion.is_active(),
        "clicking sphere compass should start a north-alignment tween"
    );
    assert_eq!(
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
        std::time::Duration::ZERO,
        "clicking sphere compass must request an immediate repaint to advance the tween"
    );

    // Advance subsequent frames (with pointer still resting on the compass)
    // to verify compass::interact does not cancel the running tween.
    for _ in 0..40 {
        let _ = run_frame(&mut app, vec![]);
    }
    assert_eq!(app.view.nav.sphere_heading, 0.0);
    // Horizon tilt and lon/lat center stay preserved.
    assert!((app.view.nav.sphere_tilt - 0.7).abs() < 1e-5);
    assert!((app.view.nav.sphere_rotation_x - 0.4).abs() < 1e-5);
    assert!((app.view.nav.sphere_rotation_y - 1.2).abs() < 1e-5);
}
