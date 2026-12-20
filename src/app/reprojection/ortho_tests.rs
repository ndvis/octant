//! The orthographic display: turning it, and its centre given by name.

use super::display_switch_tests::{moved_to, ortho_at};
use super::display_tests::era5_in;
use super::{DisplayProjection as D, OrthoCentre};

#[test]
fn turning_the_orthographic_globe_keeps_its_table() {
    let r = era5_in(&D::EqualEarth);
    let europe = moved_to(&r, ortho_at(10.0, 50.0));
    let disc = crate::data::crs::lut::GeoBounds {
        lon: [-1.0, 1.0],
        lat: [-1.0, 1.0],
    };
    assert_eq!(europe.bounds, disc);
    let pacific = moved_to(&europe, ortho_at(-150.0, 0.0));
    let centre = [(-150f64).to_radians() as f32, 0.0];
    // Only the quad's centre changes: the table and the box stay.
    assert_eq!(pacific.table.display.centre, centre);
    assert!(std::sync::Arc::ptr_eq(&europe.table.u, &pacific.table.u));
    assert_eq!(pacific.bounds, disc);
    let paris = europe.lon_lat((0.5, 0.5)).unwrap_or_default();
    assert!(
        (paris.0 - 10.0).abs() < 1e-6 && (paris.1 - 50.0).abs() < 1e-6,
        "{paris:?}"
    );
}

#[test]
fn set_projection_takes_an_orthographic_centre() {
    use crate::app::actions::{AppAction, Done};
    let mut app = crate::app::OctantApp::default();
    let ortho = AppAction::SetProjection {
        projection: "orthographic,12.5,-33.25".into(),
    };
    assert_eq!(app.dispatch(ortho), Ok(Done::ProjectionSet));
    assert_eq!(app.geo.display_projection, D::Orthographic);
    assert_eq!(app.geo.orthographic, OrthoCentre::new(12.5, -33.25));
    assert_eq!(app.geo.display_id(), "orthographic,12.500,-33.250");
    let plain = AppAction::SetProjection {
        projection: "Orthographic".into(),
    };
    assert_eq!(app.dispatch(plain), Ok(Done::ProjectionSet));
    assert_eq!(app.geo.orthographic, OrthoCentre::new(12.5, -33.25));
}

#[test]
fn picking_orthographic_with_nothing_reprojected_starts_at_0_0() {
    let mut app = crate::app::OctantApp::default();
    app.geo.orthographic = OrthoCentre::new(100.0, 10.0);
    // A pan left from the previous display must not turn the new globe.
    app.view.nav.heatmap_pan = egui::vec2(40.0, -20.0);
    app.pick_projection(D::Orthographic);
    assert_eq!(app.geo.orthographic, OrthoCentre::default());
    assert_eq!(app.view.nav.heatmap_pan, egui::Vec2::ZERO);
}

#[test]
fn dragging_turns_by_angles_and_stops_at_a_pole() {
    use egui::{Rect, pos2, vec2};
    // The globe at `centre` and the centre it turns to with the canvas centre
    // at quad `(u, v)`, display x = 2u - 1, y = 1 - 2v.
    let turn = |centre: (f64, f64), (u, v): (f32, f32)| {
        let globe = moved_to(&era5_in(&D::EqualEarth), ortho_at(centre.0, centre.1));
        let mut app = crate::app::OctantApp::default();
        app.geo.display_projection = D::Orthographic;
        app.layers.base.data.reprojection.ready = Some(std::sync::Arc::new(globe));
        app.view.nav.heatmap_pan = vec2(0.0, 1.0);
        let plot = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
        let canvas = Rect::from_center_size(pos2(100.0 * u, 100.0 * v), vec2(10.0, 10.0));
        let turned = app.recentre_orthographic(canvas, plot, crate::plots::PlotType::Heatmap);
        assert!(turned && app.view.nav.heatmap_pan == egui::Vec2::ZERO);
        (app.geo.orthographic.lon, app.geo.orthographic.lat)
    };
    let near = |(lon, lat): (f64, f64), want: (f64, f64)| {
        assert!(
            (lon - want.0).abs() < 1e-4 && (lat - want.1).abs() < 1e-4,
            "{lon} {lat}, want {want:?}"
        );
    };
    // On the equator x = sin(Δlon): the point under the centre, as before.
    near(
        turn((0.0, 0.0), (0.6, 0.5)),
        (0.2f64.asin().to_degrees(), 0.0),
    );
    // y = 0.5 is 30° north: past the pole from 80°, so it stops there.
    near(turn((0.0, 80.0), (0.5, 0.25)), (0.0, 90.0));
    near(
        turn((0.0, 80.0), (0.5, 0.55)),
        (0.0, 80.0 - 0.1f64.asin().to_degrees()),
    );
    // A pixel sideways at the pole turns the globe a pixel's angle, not 90°.
    near(
        turn((0.0, 90.0), (0.501, 0.5)),
        (0.002f64.asin().to_degrees(), 90.0),
    );
}

#[test]
fn a_typed_in_orthographic_is_not_turned() {
    use egui::{Rect, pos2, vec2};
    let globe = moved_to(&era5_in(&D::EqualEarth), ortho_at(0.0, 0.0));
    let mut app = crate::app::OctantApp::default();
    app.layers.base.data.reprojection.ready = Some(std::sync::Arc::new(globe));
    app.view.nav.heatmap_pan = vec2(5.0, 0.0);
    let plot = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
    let canvas = Rect::from_center_size(pos2(60.0, 50.0), vec2(10.0, 10.0));
    let turned = app.recentre_orthographic(canvas, plot, crate::plots::PlotType::Heatmap);
    assert_eq!((turned, app.view.nav.heatmap_pan), (false, vec2(5.0, 0.0)));
}
