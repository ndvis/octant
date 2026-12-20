//! Overlays on the base layer's grid drawn through its reprojection
//! (`renderers.rs` `sync_overlay_reprojections`, `change`).

use std::sync::Arc;

use super::DisplayProjection as D;
use super::display_switch_tests::{moved_to, ortho_at};
use super::display_tests::{era5_in, heatmap_with_dims};
use super::renderers::{Change, change};
use crate::app::layers::{Alignment, Layer, Source};

#[test]
fn overlays_follow_the_base_reprojection_they_share() {
    let r = era5_in(&D::EqualEarth);
    let europe = Arc::new(moved_to(&r, ortho_at(10.0, 50.0)));
    let pacific = Arc::new(moved_to(&europe, ortho_at(-150.0, 0.0)));
    let robinson = Arc::new(era5_in(&D::Robinson));
    assert_eq!(change(None, None), Change::Same);
    assert_eq!(change(Some(&europe), Some(&europe)), Change::Same);
    assert_eq!(change(Some(&europe), Some(&pacific)), Change::Switch);
    assert_eq!(change(Some(&europe), Some(&robinson)), Change::Rebuild);
    assert_eq!(change(None, Some(&europe)), Change::Rebuild);
    assert_eq!(change(Some(&europe), None), Change::Rebuild);
}

/// The app's first overlay.
fn overlay(app: &mut crate::app::OctantApp) -> &mut Layer {
    let (_, overlays) = app.layers.base_and_overlays_mut();
    overlays.first_mut().unwrap_or_else(|| panic!("no overlay"))
}

/// Whether the first overlay draws through `r` with a reprojected heatmap.
fn through(app: &mut crate::app::OctantApp, r: &Arc<super::Reprojection>) -> bool {
    let layer = overlay(app);
    let shared = (layer.data.reprojection.ready.as_ref()).is_some_and(|o| Arc::ptr_eq(o, r));
    let heatmap = layer.renderers.heatmap.as_ref();
    shared && heatmap.is_some_and(|h| h.is_reprojected())
}

/// An app whose base heatmap is reprojected through `r` (ERA5 in Equal
/// Earth) with one same-grid overlay synced to it; `None` without a GPU.
fn with_same_grid_overlay(test: &str) -> Option<(crate::app::OctantApp, Arc<super::Reprojection>)> {
    let Some(rs) = crate::app::test_support::render_state() else {
        eprintln!("SKIPPED {test}: no GPU device");
        return None;
    };
    let mut app = heatmap_with_dims(["lat", "lon"]);
    let r = Arc::new(era5_in(&D::EqualEarth));
    app.layers.base.data.reprojection.ready = Some(Arc::clone(&r));
    let matrix = app.layers.base.data.matrix.clone();
    app.layers.push(Source::default());
    let layer = overlay(&mut app);
    layer.data.matrix = matrix;
    layer.alignment = Alignment::SameGrid;
    app.wgpu_render_state = Some(rs);
    app.sync_overlay_reprojections();
    Some((app, r))
}

#[test]
fn a_same_grid_overlay_draws_through_the_base_reprojection() {
    let test = "a_same_grid_overlay_draws_through_the_base_reprojection";
    let Some((mut app, r)) = with_same_grid_overlay(test) else {
        return;
    };
    assert!(through(&mut app, &r));
    // Another GPU display over the same table: the overlay's heatmap is kept.
    let heatmap = overlay(&mut app).renderers.heatmap.clone();
    let robinson = Arc::new(moved_to(&r, D::Robinson.proj4()));
    app.layers.base.data.reprojection.ready = Some(Arc::clone(&robinson));
    app.sync_overlay_reprojections();
    assert!(through(&mut app, &robinson));
    let kept = overlay(&mut app).renderers.heatmap.as_ref();
    assert!(
        kept.zip(heatmap.as_ref())
            .is_some_and(|(a, b)| Arc::ptr_eq(a, b))
    );
}

#[test]
fn an_overlay_off_the_base_grid_draws_without_its_reprojection() {
    let test = "an_overlay_off_the_base_grid_draws_without_its_reprojection";
    let Some((mut app, _)) = with_same_grid_overlay(test) else {
        return;
    };
    overlay(&mut app).alignment = Alignment::Incompatible;
    app.sync_overlay_reprojections();
    let layer = overlay(&mut app);
    assert!(layer.data.reprojection.ready.is_none());
    let heatmap = layer.renderers.heatmap.as_ref();
    assert!(heatmap.is_some_and(|h| !h.is_reprojected()));
}

#[test]
fn an_overlay_with_a_pyramid_draws_without_the_base_reprojection() {
    let test = "an_overlay_with_a_pyramid_draws_without_the_base_reprojection";
    let Some((mut app, _)) = with_same_grid_overlay(test) else {
        return;
    };
    // Its heatmap is the pipeline's to build (`rebuild_2d.rs`), not checked here.
    overlay(&mut app).data.pyramid = Some(pyramid());
    app.sync_overlay_reprojections();
    assert!(overlay(&mut app).data.reprojection.ready.is_none());
}

/// A small pyramid for an overlay.
fn pyramid() -> Arc<crate::data::MatrixPyramid> {
    let values = [0.0f32; 16];
    let op = crate::data::AggregationOp::Mean;
    Arc::new(crate::data::MatrixPyramid::new(&values, 4, 4, "o", op, 2))
}

#[test]
fn lon_lat_data_keeps_the_choice_with_a_same_grid_overlay() {
    let heatmap = crate::plots::PlotType::Heatmap;
    let mut app = heatmap_with_dims(["lat", "lon"]);
    app.geo.display_projection = D::Robinson;
    app.layers.push(Source::default());
    overlay(&mut app).alignment = Alignment::SameGrid;
    assert!(overlay(&mut app).is_drawn());
    // `wanted_reprojection` starts from `display_source` (cell edges aside,
    // which this app's data has no coordinates for).
    assert!(app.projection_offered(heatmap));
    let wgs84 = Some((super::display::WGS84_PROJ4.to_string(), true));
    let source =
        |app: &crate::app::OctantApp| app.display_source(heatmap).map(|(p, g)| (p.to_string(), g));
    assert_eq!(source(&app), wgs84);
    // An overlay with a pyramid cannot follow the display: lon/lat it stays.
    overlay(&mut app).data.pyramid = Some(pyramid());
    assert!(!app.projection_offered(heatmap));
    assert_eq!(source(&app), None);
}
