//! The combining row and the selects it leads to, drawn headlessly.

use super::nav::{NodeKey, TreeScope, row_id};
use super::rgb_row::rgb_row_id;
use crate::app::OctantApp;
use crate::data::{DatasetMetadata, VariableInfo};
use crate::ui::test_input::Harness;
use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, Pos2, Rect, Ui, pos2};

const SCREEN: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1200.0, 900.0));
const ROW: &str = "RGB";

fn open_app(vars: &[(&str, &str, u64)]) -> OctantApp {
    let mut app = OctantApp::default();
    app.ui.layout.show_variables_overlay = true;
    app.load_new_metadata(DatasetMetadata {
        variables: (vars.iter())
            .map(|&(name, long_name, n)| VariableInfo {
                name: name.into(),
                long_name: Some(long_name.into()),
                shape: vec![n, n],
                dimension_names: vec!["y".into(), "x".into()],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    });
    app
}

fn draw(app: &mut OctantApp) -> impl FnMut(&mut Ui) {
    |ui| {
        super::show_variables_overlay(app, ui.ctx(), SCREEN);
        crate::ui::variables_panel::show_variable_controls(app, ui.ctx(), SCREEN);
    }
}

/// The center of the first painted text starting with `label`.
fn text_at(shapes: &[ClippedShape], label: &str) -> Option<Pos2> {
    shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(t) if t.galley.text().starts_with(label) => {
            Some(t.pos + t.galley.size() * 0.5)
        }
        _ => None,
    })
}

fn staged(app: &OctantApp) -> &str {
    app.selected.variable_info().map_or("", |v| &v.name)
}

#[test]
fn the_row_shows_only_when_variables_match() {
    let mut app = open_app(&[("a", "", 4), ("b", "", 8)]);
    let shapes = Harness::new(SCREEN).settle(3, &mut draw(&mut app));
    assert_eq!(text_at(&shapes, ROW), None);
}

#[test]
fn the_row_stages_the_colors_and_a_select_changes_one() {
    let mut app = open_app(&[
        ("mask", "", 8),
        ("b1", "Blue", 4),
        ("b2", "Green", 4),
        ("b3", "Red", 4),
        ("b4", "Red edge", 4),
    ]);
    let mut h = Harness::new(SCREEN);
    let shapes = h.settle(3, &mut draw(&mut app));
    let row = text_at(&shapes, ROW).expect("the row");
    h.click(row, &mut draw(&mut app));
    assert_eq!(staged(&app), "rgb(b3,b2,b1)");
    assert!(!app.has_plot(), "nothing is plotted");

    app.ui.layout.show_variables_overlay = false;
    app.selected.set_range(1, (1, 2), 1);
    let shapes = h.settle(8, &mut draw(&mut app));
    let red = text_at(&shapes, "b3  Red").expect("the red select");
    h.click(red, &mut draw(&mut app));
    let shapes = h.settle(3, &mut draw(&mut app));
    assert_eq!(text_at(&shapes, "mask"), None, "another grid");
    assert!(text_at(&shapes, "Red edge").is_some(), "its long name");
    let edge = text_at(&shapes, "b4").expect("offered");
    h.click(edge, &mut draw(&mut app));
    assert_eq!(staged(&app), "rgb(b4,b2,b1)");
    assert_eq!(app.selected.dim_config[1].range, (1, 2), "dimensions kept");
}

#[test]
fn arrows_pass_the_row_between_the_search_field_and_the_list() {
    let mut app = open_app(&[("a", "", 4), ("b", "", 4)]);
    let mut h = Harness::new(SCREEN);
    h.settle(3, &mut draw(&mut app));
    let mut press = |key| {
        h.key(key, Modifiers::NONE, &mut draw(&mut app));
        h.settle(2, &mut draw(&mut app));
        h.ctx.memory(|m| m.focused())
    };
    let row = Some(rgb_row_id(0));
    assert_eq!(press(Key::ArrowDown), row);
    let first = row_id(NodeKey::Variable(0), TreeScope::list(false));
    assert_eq!(press(Key::ArrowDown), Some(first));
    press(Key::ArrowUp);
    assert_eq!(press(Key::ArrowDown), row, "through the search field");
}

/// The fields of a VIIRS tile, four folders down.
fn viirs_app() -> OctantApp {
    open_app(&[
        ("HDFEOS/GRIDS/BRDF/Data Fields/Quality_I1", "", 4),
        ("HDFEOS/GRIDS/BRDF/Data Fields/Quality_I2", "", 4),
        ("HDFEOS/GRIDS/BRDF/Data Fields/Quality_I3", "", 4),
        ("HDFEOS/GRIDS/BRDF/Data Fields/Nadir_I1", "", 4),
        ("HDFEOS/GRIDS/BRDF/Data Fields/Nadir_I2", "", 4),
        ("HDFEOS/GRIDS/BRDF/Data Fields/Nadir_I3", "", 4),
        ("HDFEOS/GRIDS/BRDF/XDim", "", 8),
    ])
}

fn leaves(app: &OctantApp) -> Vec<&str> {
    let parts = crate::data::metadata::rgb::rgb_parts(staged(app)).expect("combined");
    parts.map(|p| p.rsplit('/').next().unwrap_or(p)).to_vec()
}

#[test]
fn a_select_opens_the_folders_and_its_search_picks_by_keyboard() {
    let mut app = viirs_app();
    app.selected.variable_idx = 3;
    let mut h = Harness::new(SCREEN);
    let shapes = h.settle(3, &mut draw(&mut app));
    let row = text_at(&shapes, ROW).expect("the row");
    h.click(row, &mut draw(&mut app));
    assert_eq!(leaves(&app), ["Nadir_I1", "Nadir_I2", "Nadir_I3"]);

    app.ui.layout.show_variables_overlay = false;
    let shapes = h.settle(8, &mut draw(&mut app));
    assert_eq!(text_at(&shapes, "HDFEOS"), None, "a select shows the leaf");
    let red = text_at(&shapes, "Nadir_I1").expect("the red select");
    h.click(red, &mut draw(&mut app));
    let shapes = h.settle(8, &mut draw(&mut app));
    let folder = text_at(&shapes, "HDFEOS/GRIDS/BRDF/Data Fields").expect("one folder");
    assert!(text_at(&shapes, "Nadir_I3").is_some(), "opened");
    h.click(folder, &mut draw(&mut app));
    let shapes = h.settle(12, &mut draw(&mut app));
    assert_eq!(text_at(&shapes, "Quality_I1"), None, "folded");
    h.click(folder, &mut draw(&mut app));
    let shapes = h.settle(12, &mut draw(&mut app));
    let last = text_at(&shapes, "Quality_I3").expect("grown back");
    let height = last.y - folder.y;
    assert!(height > 60.0, "three rows below the folder: {height}");
    let search = text_at(&shapes, "Search").expect("the search field");
    h.click(search, &mut draw(&mut app));
    assert_eq!(text_at(&shapes, "XDim"), None, "another grid");

    h.frame(vec![Event::Text("quality_i2".into())], &mut draw(&mut app));
    let shapes = h.settle(8, &mut draw(&mut app));
    assert_eq!(text_at(&shapes, "Quality_I3"), None, "filtered");
    h.key(Key::Enter, Modifiers::NONE, &mut draw(&mut app));
    h.settle(3, &mut draw(&mut app));
    assert_eq!(leaves(&app), ["Quality_I2", "Nadir_I2", "Nadir_I3"]);
    assert!(!egui::Popup::is_any_open(&h.ctx), "a pick closes it");
}

#[test]
fn plus_adds_combinations_that_are_listed_edited_and_deleted() {
    let mut app = viirs_app();
    app.selected.variable_idx = 3;
    let mut h = Harness::new(SCREEN);
    let listed = |app: &OctantApp| app.rgb_rasters().to_vec();
    let shapes = h.settle(3, &mut draw(&mut app));
    let plus = text_at(&shapes, ROW).expect("the row");
    h.click(plus, &mut draw(&mut app));
    let first = staged(&app).to_string();
    let shapes = h.settle(3, &mut draw(&mut app));
    assert!(text_at(&shapes, "Nadir_I1, I2, I3").is_some(), "listed");

    h.click(plus, &mut draw(&mut app));
    let second = staged(&app).to_string();
    assert_ne!(second, first, "another one");
    assert_eq!(listed(&app), [first.clone(), second.clone()]);

    let idx = app.selected.variable_idx;
    assert_eq!(app.replace_rgb(&second, [3, 3, 4]), Some(idx + 1));
    let edited = listed(&app);
    assert_eq!((edited.len(), &edited[0]), (2, &first), "edited in place");
    app.selected.variable_idx = idx + 1;

    h.settle(3, &mut draw(&mut app));
    for left in [vec![first.clone()], Vec::new()] {
        let row = h
            .ctx
            .read_response(rgb_row_id(left.len() + 1))
            .expect("a row");
        let trash = pos2(row.rect.right() + 20.0, row.rect.center().y);
        h.click(trash, &mut draw(&mut app));
        assert_eq!(listed(&app), left);
        h.settle(3, &mut draw(&mut app));
    }
    assert!(staged(&app).ends_with("Nadir_I1"), "its red band instead");
}

#[test]
fn losing_overviews_on_band_change_clamps_selection_to_gpu_limits() {
    use crate::data::multiscale::{LevelRef, Multiscale, ScaleLevel};
    use crate::plots::common::MAX_GPU_STORAGE_BUFFER_ELEMENTS;
    use std::sync::Arc;

    let make = |name: &str, n: u64| VariableInfo {
        name: name.into(),
        shape: vec![n, n],
        chunk_shape: vec![256, 256],
        dimension_names: vec!["y".into(), "x".into()],
        ..Default::default()
    };
    let mut meta = DatasetMetadata::default();
    for name in ["r", "g", "b"] {
        let low = format!("low/{name}");
        let mut vars = [make(name, 20_000), make(&low, 1_000)];
        let set = Arc::new(
            Multiscale::new(
                name.into(),
                vars[0].dimension_names.clone(),
                vec![
                    ScaleLevel {
                        path: name.into(),
                        shape: vec![20_000, 20_000],
                        factor: vec![1.0, 1.0],
                        offset: vec![0.0, 0.0],
                    },
                    ScaleLevel {
                        path: low,
                        shape: vec![1_000, 1_000],
                        factor: vec![20.0, 20.0],
                        offset: vec![0.0, 0.0],
                    },
                ],
            )
            .expect("stack"),
        );
        for (level, var) in vars.iter_mut().enumerate() {
            var.multiscale = Some(LevelRef {
                set: Arc::clone(&set),
                level,
            });
        }
        meta.variables.extend(vars);
    }
    // Same-grid variable with no overviews.
    meta.variables.push(make("flat", 20_000));

    let mut app = OctantApp::default();
    app.load_new_metadata(meta);
    let idx = app.combine_rgb([0, 2, 4]).expect("multiscale rgb");
    super::apply_selection(&mut app, idx, crate::app::layers::LevelChoice::Auto);
    assert_eq!(app.selected.dim_config[1].range, (0, 19_999));
    assert_eq!(app.selected.dim_config[2].range, (0, 19_999));

    let mut h = Harness::new(SCREEN);
    let shapes = h.settle(8, &mut draw(&mut app));
    let red = text_at(&shapes, "r").expect("the red select");
    h.click(red, &mut draw(&mut app));
    let shapes = h.settle(4, &mut draw(&mut app));
    let flat = text_at(&shapes, "flat").expect("flat offered");
    h.click(flat, &mut draw(&mut app));
    h.settle(3, &mut draw(&mut app));

    assert_eq!(staged(&app), "rgb(flat,g,b)");
    let y_span = app.selected.dim_config[1].range.1 - app.selected.dim_config[1].range.0 + 1;
    let x_span = app.selected.dim_config[2].range.1 - app.selected.dim_config[2].range.0 + 1;
    assert!(
        y_span * x_span <= MAX_GPU_STORAGE_BUFFER_ELEMENTS,
        "{y_span} x {x_span} exceeds GPU limit"
    );
}
