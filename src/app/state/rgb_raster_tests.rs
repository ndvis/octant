//! Combined variables in the app: they open in color whatever the format and
//! keep their indices across datasets.

use crate::app::Format;
use crate::app::OctantApp;
use crate::app::actions::{AppAction, Failure};
use crate::app::layers::LayerId;
use crate::app::state::dimension_defaults::init_layer_composite_defaults;
use crate::app::test_support::{add_memory_dataset, memory_app};
use crate::data::crs::CrsRef;
use crate::data::{DatasetMetadata, VariableInfo};
use crate::i18n::{PlotKey, tr};

const SRC: &str = "https://rgb-raster.test/combined.zarr";

/// The memory dataset opened at [`SRC`], none of it plotted.
fn opened() -> OctantApp {
    let mut app = OctantApp::default();
    let meta = add_memory_dataset(&mut app, SRC);
    let id = Format::source_id(Format::Zarr, SRC);
    if let Some(dataset) = app.data.dataset_manager.get_mut(&id) {
        dataset.metadata = Some(meta);
    }
    assert!(app.try_activate_dataset(SRC));
    app
}

fn index(app: &OctantApp, name: &str) -> usize {
    let meta = app.selected.metadata.as_ref().expect("a dataset");
    let mut names = meta.variables.iter().map(|v| v.name.trim_matches('/'));
    names.position(|v| v == name).expect(name)
}

/// `(tint, name)` of each channel `var` opens with in a dataset of `format`,
/// and whether it opens as a composite.
fn opens(format: Format, meta: &DatasetMetadata, idx: usize) -> (Vec<([u8; 3], String)>, bool) {
    let mut app = OctantApp::default();
    let base = app.layers.base.selection_mut();
    (base.format, base.variable_idx) = (format, idx);
    base.metadata = Some(meta.clone());
    init_layer_composite_defaults(&mut app, LayerId::BASE, &meta.variables[idx]);
    let composite = &app.layers.base.composite;
    let configs = composite.channel_configs.iter();
    let channels = configs.map(|c| (c.color_rgb, c.name.clone())).collect();
    (channels, composite.enabled)
}

#[test]
fn combined_variables_open_in_color_in_every_format() {
    let band = |i: usize| VariableInfo {
        name: format!("band_{i}"),
        long_name: Some(format!("Name {i}")),
        shape: vec![5, 4],
        dimension_names: vec!["y".into(), "x".into()],
        ..Default::default()
    };
    let raster = VariableInfo {
        name: "raster".into(),
        shape: vec![3, 5, 4],
        dimension_names: vec!["band".into(), "y".into(), "x".into()],
        ..Default::default()
    };
    let mut meta = DatasetMetadata {
        store_type: "GeoTIFF".into(),
        variables: vec![raster, band(1), band(2), band(3)],
        ..Default::default()
    };
    let idx = meta.add_rgb([3, 2, 1]).expect("one grid");
    let channels = |names: [&str; 3]| {
        let tints = [[255, 0, 0], [0, 255, 0], [0, 0, 255]];
        let channels = tints.into_iter().zip(names.map(String::from));
        (channels.collect::<Vec<_>>(), true)
    };
    let named = channels(["Name 3", "Name 2", "Name 1"]);
    assert_eq!(opens(Format::GeoTiff, &meta, idx), named);
    assert_eq!(opens(Format::Zarr, &meta, idx), named);
    // Channel configs alone choose the blend: a GeoTIFF's bands have none.
    assert_eq!(opens(Format::GeoTiff, &meta, 0), (Vec::new(), true));
}

#[test]
fn a_combination_is_its_own_variable_when_its_dataset_is_staged_again() {
    let mut app = opened();
    let (t2m, sst) = (index(&app, "t2m"), index(&app, "sst"));
    let first = app.combine_rgb([t2m, sst, sst]).expect("one grid");
    let elev = index(&app, "elev");
    assert_eq!(app.combine_rgb([t2m, sst, elev]), None, "another grid");
    let other = add_memory_dataset(&mut app, "memory://other");
    app.load_new_metadata(other);
    assert!(app.try_activate_dataset(SRC));
    assert_eq!(app.combine_rgb([sst, t2m, t2m]), Some(first + 1));
    assert_eq!(app.combine_rgb([t2m, sst, sst]), Some(first));
}

#[test]
fn a_combination_of_unknown_variables_is_not_found() {
    let mut app = opened();
    let path = "rgb(t2m,nope,sst)".to_string();
    let outcome = app.dispatch(AppAction::SelectVariable { path: path.clone() });
    let Err(Failure::NotFound { text, .. }) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(text, path);
}

#[test]
fn channels_on_a_lon_lat_crs_are_geographic() {
    let (mut app, mut meta) = memory_app();
    let rgb = meta.variables.iter().position(|v| v.name.ends_with("rgb"));
    let rgb = rgb.expect("rgb");
    for (crs, geographic) in [
        (None, false),
        (Some(CrsRef::Epsg(4326)), true),
        (Some(CrsRef::Epsg(32636)), false),
    ] {
        meta.variables[rgb].crs = crs.clone();
        let base = app.layers.base.selection_mut();
        (base.metadata, base.variable_idx) = (Some(meta.clone()), rgb);
        init_layer_composite_defaults(&mut app, LayerId::BASE, &meta.variables[rgb]);
        assert_eq!(app.plot_is_geographic(), geographic, "{crs:?}");
    }
}

#[test]
fn a_source_being_typed_leaves_the_staged_datasets_list() {
    let mut app = opened();
    let (t2m, sst) = (index(&app, "t2m"), index(&app, "sst"));
    let first = app.combine_rgb([t2m, sst, sst]).expect("one grid");
    app.selected.store_target.push_str("/typed");
    assert_eq!(app.rgb_rasters().len(), 1);
    let second = app.combine_rgb([sst, t2m, t2m]);
    assert_eq!(second, Some(first + 1));
    let listed = app.rgb_rasters().to_vec();
    assert_eq!(listed.len(), 2);
    assert!(app.try_activate_dataset(SRC), "staged again");
    assert_eq!(app.rgb_rasters(), listed);
    assert_eq!(app.combine_rgb([sst, t2m, t2m]), second, "the same index");
}

#[test]
fn combinations_are_not_among_the_datasets_variables() {
    let mut app = opened();
    let tools = |app: &OctantApp| format!("{:?}", app.tools());
    let before = tools(&app);
    let (t2m, sst) = (index(&app, "t2m"), index(&app, "sst"));
    assert!(app.combine_rgb([t2m, sst, sst]).is_some());
    assert!(!tools(&app).contains("rgb("), "{before}");
}

#[test]
fn describe_variable_resolves_rgb_without_listing_and_clear_drops_list() {
    let mut app = opened();
    let describe = || AppAction::DescribeVariable {
        path: Some("rgb(t2m,sst,sst)".into()),
    };
    let mut outcome = app.dispatch(describe());
    for _ in 0..200 {
        if !matches!(outcome, Err(Failure::Reading)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        app.poll_coordinate_results();
        outcome = app.dispatch(describe());
    }
    assert!(
        matches!(
            outcome,
            Ok(crate::app::actions::Done::VariableShown { ref name, .. })
                if name == "rgb(t2m,sst,sst)"
        ),
        "{outcome:?}"
    );
    assert!(app.rgb_rasters().is_empty(), "describing does not list");

    let (t2m, sst) = (index(&app, "t2m"), index(&app, "sst"));
    assert!(app.combine_rgb([t2m, sst, sst]).is_some());
    assert_eq!(app.rgb_rasters().len(), 1);
    app.clear_all_datasets();
    assert!(app.data.rgb_rasters.is_empty());
}

#[test]
fn a_dataset_opened_again_tells_its_combinations_apart_and_lists_none() {
    let mut app = opened();
    let (t2m, sst) = (index(&app, "t2m"), index(&app, "sst"));
    let first = app.combine_rgb([t2m, sst, sst]).expect("one grid");
    app.selected.variable_idx = first;
    app.sync_plotted_state_from_selected();
    assert!(!app.is_exploring_unplotted_variable());
    let layer = Some(tr(PlotKey::OverlayAlreadyLayer));
    assert_eq!(app.overlay_unavailable_for(first), layer);
    let names = |app: &OctantApp| {
        let configs = app.layers.base.composite.channel_configs.iter();
        configs.map(|c| c.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(names(&app), ["t2m", "sst", "sst"]);

    let id = Format::source_id(Format::Zarr, SRC);
    app.remove_dataset(&id);
    let meta = add_memory_dataset(&mut app, SRC);
    if let Some(dataset) = app.data.dataset_manager.get_mut(&id) {
        dataset.metadata = Some(meta);
    }
    assert!(app.try_activate_dataset(SRC));
    assert_eq!(app.rgb_rasters(), [""; 0], "closed with its dataset");

    let second = app.combine_rgb([sst, t2m, t2m]).expect("one grid");
    assert_eq!(second, first, "the plotted one's index");
    app.selected.variable_idx = second;
    assert!(app.is_exploring_unplotted_variable());
    assert_eq!(app.overlay_unavailable_for(second), None);
    app.sync_plotted_state_from_selected();
    assert_eq!(names(&app), ["sst", "t2m", "t2m"]);
    assert!(!app.is_exploring_unplotted_variable());
}

#[test]
fn combining_time_lat_variables_assigns_two_spatial_axes_without_animating() {
    let mut app = OctantApp::default();
    let var = |name: &str| VariableInfo {
        name: name.into(),
        shape: vec![10, 20],
        dimension_names: vec!["time".into(), "lat".into()],
        ..Default::default()
    };
    let mut meta = DatasetMetadata {
        variables: vec![var("t"), var("u"), var("v")],
        ..Default::default()
    };
    let idx = meta.add_rgb([0, 1, 2]).expect("one grid");
    let rgb = meta.variables[idx].clone();
    app.load_new_metadata(meta);
    crate::app::state::dimension_defaults::init_variable_dimension_defaults(&mut app, &rgb);
    assert_eq!(
        app.selected.dim_config[0].spatial,
        crate::app::SpatialRole::None
    );
    assert_eq!(
        app.selected.dim_config[1].spatial,
        crate::app::SpatialRole::X
    );
    assert_eq!(
        app.selected.dim_config[1].animation,
        crate::app::AnimationRole::None
    );
    assert_eq!(
        app.selected.dim_config[2].spatial,
        crate::app::SpatialRole::Y
    );
}

#[test]
fn describing_another_rgb_on_reopened_dataset_keeps_staged_variable_and_select_switches() {
    let mut app = opened();
    let (t2m, sst) = (index(&app, "t2m"), index(&app, "sst"));
    let first = app.combine_rgb([t2m, sst, sst]).expect("one grid");
    app.selected.variable_idx = first;
    app.sync_plotted_state_from_selected();

    let id = Format::source_id(Format::Zarr, SRC);
    app.remove_dataset(&id);
    let meta = add_memory_dataset(&mut app, SRC);
    if let Some(dataset) = app.data.dataset_manager.get_mut(&id) {
        dataset.metadata = Some(meta);
    }
    assert!(app.try_activate_dataset(SRC));
    app.revert_selected_state_to_plotted();
    assert_eq!(
        app.selected.variable_info().map(|v| v.name.as_str()),
        Some("rgb(t2m,sst,sst)")
    );
    let gen_before = app.selected.metadata_generation;

    app.dispatch(AppAction::DescribeVariable {
        path: Some("rgb(sst,t2m,t2m)".into()),
    })
    .ok();
    assert_eq!(
        app.selected.variable_info().map(|v| v.name.as_str()),
        Some("rgb(t2m,sst,sst)"),
        "describing must not change the staged variable"
    );
    assert_ne!(app.selected.metadata_generation, gen_before);

    let outcome = app.dispatch(AppAction::SelectVariable {
        path: "rgb(sst,t2m,t2m)".into(),
    });
    assert_eq!(
        outcome,
        Ok(crate::app::actions::Done::Selected(
            "rgb(sst,t2m,t2m)".into()
        ))
    );
    assert_eq!(
        app.selected.variable_info().map(|v| v.name.as_str()),
        Some("rgb(sst,t2m,t2m)")
    );
}

#[test]
fn rgb_overlay_does_not_share_base_band_dimension() {
    let band = |i: usize| VariableInfo {
        name: format!("band_{i}"),
        shape: vec![5, 4],
        dimension_names: vec!["y".into(), "x".into()],
        ..Default::default()
    };
    let raster = VariableInfo {
        name: "raster".into(),
        shape: vec![6, 5, 4],
        dimension_names: vec!["band".into(), "y".into(), "x".into()],
        ..Default::default()
    };
    let mut meta = DatasetMetadata {
        store_type: "GeoTIFF".into(),
        variables: vec![raster, band(1), band(2), band(3)],
        ..Default::default()
    };
    let rgb_idx = meta.add_rgb([3, 2, 1]).expect("one grid");
    let mut app = OctantApp::default();
    app.selected.format = Format::GeoTiff;
    app.selected.store_target = "memory://tiff".into();
    app.load_new_metadata(meta);
    // Base is 6-band raster pinned to band 0.
    app.selected.variable_idx = 0;
    app.selected.set_range(0, (0, 0), 0);
    app.sync_plotted_state_from_selected();

    // Add rgb(band_3,band_2,band_1) as overlay.
    let overlay_sel =
        crate::app::layers::overlay_selection(app.layers.base.selection(), &app.selected, rgb_idx)
            .expect("overlay selection");
    let id = app.layers.push(crate::app::layers::Source::default());
    *app.layers.get_mut(id).expect("overlay").selection_mut() = overlay_sel;
    let rgb_var = app.layer_variable_info(id).expect("rgb var").clone();
    init_layer_composite_defaults(&mut app, id, &rgb_var);
    app.fit_overlay_channels(id);
    assert_eq!(app.overlay_own_channel(id), Some(0));
    assert_eq!(app.layer_channel_range(id), (0, usize::MAX));
    assert_eq!(
        app.layers.get(id).expect("overlay").selection().dim_config[0].range,
        (0, 2)
    );
}

#[test]
fn rgb_and_banded_overviews_match_in_both_directions() {
    use crate::data::multiscale::{LevelRef, Multiscale, ScaleLevel};
    use std::sync::Arc;

    let make = |name: &str, dims: &[&str], shape: &[u64]| VariableInfo {
        name: name.into(),
        shape: shape.to_vec(),
        chunk_shape: shape.to_vec(),
        dimension_names: dims.iter().map(|&d| d.into()).collect(),
        ..Default::default()
    };
    let link = |name: &str, vars: &mut [VariableInfo], levels: Vec<ScaleLevel>| {
        let set = Arc::new(
            Multiscale::new(name.into(), vars[0].dimension_names.clone(), levels).expect("stack"),
        );
        for (level, var) in vars.iter_mut().enumerate() {
            var.multiscale = Some(LevelRef {
                set: Arc::clone(&set),
                level,
            });
        }
    };
    let mut meta = DatasetMetadata::default();
    // 4-band raster with overview level 1 (half resolution).
    let mut raster = [
        make("raster", &["band", "y", "x"], &[4, 8, 8]),
        make("low/raster", &["band", "y", "x"], &[4, 4, 4]),
    ];
    link(
        "raster",
        &mut raster,
        vec![
            ScaleLevel {
                path: "raster".into(),
                shape: vec![4, 8, 8],
                factor: vec![1.0, 1.0, 1.0],
                offset: vec![0.0; 3],
            },
            ScaleLevel {
                path: "low/raster".into(),
                shape: vec![4, 4, 4],
                factor: vec![1.0, 2.0, 2.0],
                offset: vec![0.0; 3],
            },
        ],
    );
    meta.variables.extend(raster);

    // Three single-band variables with matching overview level 1.
    for name in ["band_1", "band_2", "band_3"] {
        let low = format!("low/{name}");
        let mut vars = [
            make(name, &["y", "x"], &[8, 8]),
            make(&low, &["y", "x"], &[4, 4]),
        ];
        link(
            name,
            &mut vars,
            vec![
                ScaleLevel {
                    path: name.into(),
                    shape: vec![8, 8],
                    factor: vec![1.0, 1.0],
                    offset: vec![0.0; 2],
                },
                ScaleLevel {
                    path: low,
                    shape: vec![4, 4],
                    factor: vec![2.0, 2.0],
                    offset: vec![0.0; 2],
                },
            ],
        );
        meta.variables.extend(vars);
    }
    let b1 = meta
        .variables
        .iter()
        .position(|v| v.name == "band_1")
        .expect("b1");
    let b2 = meta
        .variables
        .iter()
        .position(|v| v.name == "band_2")
        .expect("b2");
    let b3 = meta
        .variables
        .iter()
        .position(|v| v.name == "band_3")
        .expect("b3");
    let rgb0 = meta.add_rgb([b3, b2, b1]).expect("combined");
    let rgb1 = rgb0 + 1;
    assert_eq!(
        meta.variables[rgb1].name,
        "rgb(low/band_3,low/band_2,low/band_1)"
    );

    // 4-band raster level 1 as base -> RGB overlay picks its level 1.
    assert_eq!(
        crate::app::multiscale::level_matching(Some(&meta.variables[1]), &meta, rgb0),
        rgb1
    );
    // RGB level 1 as base -> 4-band raster overlay picks its level 1.
    assert_eq!(
        crate::app::multiscale::level_matching(Some(&meta.variables[rgb1]), &meta, 0),
        1
    );
}

#[test]
fn reopened_rgb_at_same_index_resets_locked_color_range() {
    let mut app = opened();
    let (t2m, sst) = (index(&app, "t2m"), index(&app, "sst"));
    let first = app.combine_rgb([t2m, sst, sst]).expect("one grid");
    app.selected.variable_idx = first;
    app.sync_plotted_state_from_selected();

    let vol = |min: f32, max: f32| crate::data::VolumeData {
        width: 2,
        height: 2,
        depth: 1,
        values: vec![min, max, min, max],
        min_val: min,
        max_val: max,
        dataset_name: String::new(),
    };
    app.rebuild_pipeline_with_volume_data(LayerId::BASE, vol(0.0, 10.0));
    app.layers.base.color.set_range(2.0, 8.0, true);
    assert!(app.layers.base.color.lock_bounds);

    let id = Format::source_id(Format::Zarr, SRC);
    app.remove_dataset(&id);
    let meta = add_memory_dataset(&mut app, SRC);
    if let Some(dataset) = app.data.dataset_manager.get_mut(&id) {
        dataset.metadata = Some(meta);
    }
    assert!(app.try_activate_dataset(SRC));
    let second = app.combine_rgb([sst, t2m, t2m]).expect("one grid");
    assert_eq!(second, first, "same index as previous combination");
    app.selected.variable_idx = second;
    app.sync_plotted_state_from_selected();

    app.rebuild_pipeline_with_volume_data(LayerId::BASE, vol(100.0, 200.0));
    assert!(!app.layers.base.color.lock_bounds);
    assert_eq!(
        (
            app.layers.base.color.range_min,
            app.layers.base.color.range_max
        ),
        (100.0, 200.0)
    );
}

#[test]
fn reordered_reopened_dataset_combines_parts_by_name() {
    let mut app = opened();
    let (t2m, sst) = (index(&app, "t2m"), index(&app, "sst"));
    app.selected.variable_idx = t2m;
    app.sync_plotted_state_from_selected();

    // Reopen with an extra variable inserted at the front, shifting indices by +1.
    let id = Format::source_id(Format::Zarr, SRC);
    let mut reopened = app.selected.metadata.clone().expect("meta");
    reopened.variables.insert(
        0,
        VariableInfo {
            name: "new_front".into(),
            shape: vec![2, 2],
            dimension_names: vec!["y".into(), "x".into()],
            ..Default::default()
        },
    );
    if let Some(dataset) = app.data.dataset_manager.get_mut(&id) {
        dataset.metadata = Some(reopened);
    }
    // Staged still holds the older plotted metadata (indices t2m, sst).
    let idx = app.combine_rgb([t2m, sst, sst]).expect("combined by name");
    let meta = app.selected.metadata.as_ref().expect("meta");
    assert_eq!(meta.variables[idx].name, "rgb(t2m,sst,sst)");
    assert_eq!(
        app.ui
            .cached_variable_tree
            .as_ref()
            .map(|t| t.total_variable_count()),
        Some(meta.build_variable_tree().total_variable_count())
    );
}
