//! The windows a `t2m(time, latitude, longitude)` variable is read in: its
//! default ranges and the request of the shown block follow its stored chunks
//! (as NetCDF, Zarr and GRIB report them), every dimension one chunk until the
//! user widens it.

use crate::app::layers::LayerId;
use crate::app::{AnimationRole, OctantApp, SpatialRole};
use crate::data::slice_request::DimensionSelection;
use crate::data::{DatasetMetadata, VariableInfo};

/// An app with `t2m(time=366, latitude=720, longitude=1440)` stored in
/// chunks of `chunk` selected with its default roles.
fn t2m(chunk: [u64; 3]) -> OctantApp {
    let var = VariableInfo {
        name: "t2m".to_string(),
        data_type: "float32".to_string(),
        shape: vec![366, 720, 1440],
        dimension_names: vec!["time".into(), "latitude".into(), "longitude".into()],
        chunk_shape: chunk.to_vec(),
        ..Default::default()
    };
    let mut app = OctantApp::default();
    app.selected.metadata = Some(DatasetMetadata {
        name: "t2m".to_string(),
        store_type: "NetCDF".to_string(),
        variables: vec![var.clone()],
        ..Default::default()
    });
    crate::app::dimension_defaults::init_variable_dimension_defaults(&mut app, &var);
    app
}

/// The selections of the next plot's block request, as the load path builds it
/// (`block_loading/load.rs`).
fn shown(app: &mut OctantApp) -> Vec<DimensionSelection> {
    let Some(request) = app.staged_layer_request(LayerId::BASE) else {
        return Vec::new();
    };
    let anim_dim = request.anim_dim;
    app.request_at_current_step(LayerId::BASE, &request, anim_dim)
        .0
        .selections
}

fn range(start: usize, end: usize) -> DimensionSelection {
    DimensionSelection::Range { start, end }
}

/// Time made a plain dimension: neither spatial nor animated.
fn still_time(app: &mut OctantApp) {
    let none = (SpatialRole::None, AnimationRole::None);
    crate::app::dimension_defaults::apply_role_change(0, none.0, none.1, app);
}

/// A variable stored in one piece (contiguous) is one chunk: the default plot
/// reads all of it, animated or not.
#[test]
fn a_variable_in_one_piece_is_read_whole() {
    let whole = [range(0, 366), range(0, 720), range(0, 1440)];
    let mut app = t2m([366, 720, 1440]);
    assert_eq!(app.selected.animated_dim(), Some(0));
    assert_eq!(shown(&mut app), whole, "animated time");
    still_time(&mut app);
    assert_eq!(shown(&mut app), whole, "time left as is");
}

/// A step picked on a collapsed time reads that step; the whole range picked
/// by hand reads it all.
#[test]
fn a_picked_step_or_range_reads_just_that() {
    let mut app = t2m([366, 720, 1440]);
    still_time(&mut app);
    app.selected.set_index(0, 10);
    let step = [DimensionSelection::Index(10), range(0, 720), range(0, 1440)];
    assert_eq!(shown(&mut app), step);
    app.selected.set_range(0, (0, 365), 0);
    assert_eq!(shown(&mut app)[0], range(0, 366), "the whole range");
}

/// Chunks along time only: the default plot reads one time chunk.
#[test]
fn a_time_chunk_reads_its_steps() {
    let mut app = t2m([6, 720, 1440]);
    let first = [range(0, 6), range(0, 720), range(0, 1440)];
    assert_eq!(shown(&mut app), first);
}

/// Spatial ranges default to one chunk too: chunks of `6 x 8 x 15` (ERA5 t2m
/// in `dev/test-data`) plot an 8 x 15 corner until the user widens them.
#[test]
fn spatial_defaults_follow_the_chunk() {
    let mut app = t2m([6, 8, 15]);
    let corner = [range(0, 6), range(0, 8), range(0, 15)];
    assert_eq!(shown(&mut app), corner);
}
