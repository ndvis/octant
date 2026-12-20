//! A Points plot's colour and size attributes, point size, size range and Z-scale travel in
//! its link, and apply before it plots.

use super::parse_share;
use crate::app::OctantApp;
use crate::app::actions::{AppAction, Done, Failure, PointsSetting};
use crate::data::{DatasetMetadata, VariableInfo};
use crate::plots::PlotType;

/// An app whose selected dataset holds points with `Z`, `Intensity` and `Classification`.
fn points_app() -> OctantApp {
    let mut app = OctantApp::default();
    let mut var = VariableInfo {
        name: "Points(x,y,z)".to_owned(),
        ..Default::default()
    };
    let attrs = "Z,Intensity,Classification".to_owned();
    var.attributes.insert("point_attributes".to_owned(), attrs);
    app.selected.metadata = Some(DatasetMetadata {
        variables: vec![var],
        ..Default::default()
    });
    app
}

#[test]
fn the_points_settings_are_written_for_a_points_plot() {
    let mut app = OctantApp::default();
    let cfg = &mut app.view.plot_configs.points;
    cfg.color_by = "Intensity".to_owned();
    cfg.size_by = Some("Classification".to_owned());
    (cfg.point_size, cfg.vertical_exaggeration) = (3.0, 2.5);
    (cfg.size_min_factor, cfg.size_max_factor) = (0.25, 4.0);
    let mut q = String::new();
    app.points_pairs(PlotType::Points, &mut q);
    assert_eq!(
        q,
        "point_color=Intensity&point_size_by=Classification&point_size=3\
         &point_size_range=0.25..4&zscale=2.5"
    );
    let mut none = String::new();
    app.points_pairs(PlotType::Heatmap, &mut none);
    assert_eq!(none, "");
}

#[test]
fn a_link_sets_the_points_settings_before_it_plots() {
    let link = "?src=https://x.org/a.copc.laz&var=Points(x,y,z)&plot=points\
                &point_color=Intensity&point_size_by=none&point_size=3\
                &point_size_range=0.25..4&zscale=2.5";
    let actions = parse_share(link).unwrap_or_default();
    let points = PointsSetting {
        color_by: Some("Intensity".to_owned()),
        size_by: Some("none".to_owned()),
        point_size: Some(3.0),
        size_min: Some(0.25),
        size_max: Some(4.0),
        z_scale: Some(2.5),
    };
    let plot = AppAction::Plot {
        plot_type: Some("points".to_owned()),
    };
    let at = actions.iter().position(|a| *a == plot);
    assert_eq!(
        at.and_then(|i| actions.get(i.checked_sub(1)?)),
        Some(&AppAction::SetPointsStyle { points })
    );
}

#[test]
fn the_settings_apply_to_the_selected_points_and_refuse_unknown_attributes() {
    let mut app = points_app();
    let points = PointsSetting {
        color_by: Some("Intensity".to_owned()),
        size_by: Some("Classification".to_owned()),
        point_size: Some(40.0),
        size_min: Some(0.25),
        size_max: Some(4.0),
        z_scale: Some(2.5),
    };
    let done = app.dispatch(AppAction::SetPointsStyle { points });
    assert_eq!(done, Ok(Done::ColorStyleSet));
    let cfg = &app.view.plot_configs.points;
    assert_eq!(cfg.color_by, "Intensity");
    assert_eq!(cfg.size_by.as_deref(), Some("Classification"));
    assert_eq!(cfg.point_size, 16.0, "clamped to the slider's range");
    assert_eq!((cfg.size_min_factor, cfg.size_max_factor), (0.25, 4.0));
    assert_eq!(cfg.vertical_exaggeration, 2.5);
    let unknown = PointsSetting {
        color_by: Some("Temperature".to_owned()),
        ..Default::default()
    };
    let failed = app.dispatch(AppAction::SetPointsStyle { points: unknown });
    let no_value = Failure::NoValue {
        dim: "color_by".to_owned(),
        value: "Temperature".to_owned(),
    };
    assert_eq!(failed, Err(no_value));
    assert_eq!(
        app.view.plot_configs.points.color_by, "Intensity",
        "unchanged"
    );
}
