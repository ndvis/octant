//! Ignored integration tests against the real LiDAR files in `dev/test-data/`.

use std::collections::BTreeSet;

use crate::data::blocks::BlockStore;
use crate::data::points::{PointBatchSource, PointViewQuery, SceneTransform};
use crate::data::points_job::{BatchRef, Fields};

use super::attributes::GpsTimeKind;
use super::store::LasBlockStore;

#[test]
#[ignore = "Requires local dev/test-data/GKOT_593_177.copc.laz"]
fn inspect_dev_copc_file() {
    let store = LasBlockStore::open("dev/test-data/GKOT_593_177.copc.laz").unwrap();
    let meta = store.inspect().unwrap();
    assert_eq!(meta.store_type, "COPC");
    assert_eq!(store.header().point_format, 8);
    assert_eq!(store.header().point_count, 20_843_576);
    assert_eq!(store.header().gps_time_kind, GpsTimeKind::AdjustedStandard);
    assert!(store.header().crs.wkt.is_some());
    assert!(store.header().copc_info.is_some());

    let hier = store.copc_hierarchy(None).unwrap();
    assert_eq!(hier.nodes.len(), 1897);

    // Load initial coarsest batches, switch color & size, refine under a close camera, and hover-inspect.
    let batches = store.load_initial_batches("Z", None, 200_000).unwrap();
    assert!(!batches.is_empty());
    let total_loaded: usize = batches.iter().map(|b| b.point_count()).sum();
    assert!(total_loaded > 0 && total_loaded <= 200_000);
    let refs: Vec<BatchRef> = batches.iter().map(BatchRef::of).collect();

    let cls = store.reload_color(&refs, "Classification").unwrap();
    assert_eq!(cls.len(), batches.len());

    let sz = store.reload_size(&refs, "Intensity").unwrap();
    assert_eq!(sz.len(), batches.len());

    // Direct single-channel Red, RGB composite, and RGBA (Intensity) composite.
    let red_only = store.reload_color(&refs, "Red").unwrap();
    assert_eq!(red_only.len(), batches.len());
    assert!(
        red_only[0].1.iter().any(|&v| {
            let bits = v.to_bits();
            (bits & 0xFF) > 0 && ((bits >> 8) & 0xFFFF) == 0 && (bits >> 24) == 255
        }),
        "Direct Red should pack non-zero red, zero green/blue, full alpha"
    );

    let rgb = store.reload_color(&refs, "RGB").unwrap();
    assert_eq!(rgb.len(), batches.len());
    assert!(
        rgb[0].1.iter().any(|&v| {
            let bits = v.to_bits();
            (bits & 0xFF) > 0
                && ((bits >> 8) & 0xFF) > 0
                && ((bits >> 16) & 0xFF) > 0
                && (bits >> 24) == 255
        }),
        "RGB composite should pack non-zero R, G, B with alpha 255"
    );

    let rgba = store.reload_color(&refs, "RGBA (Intensity)").unwrap();
    assert_eq!(rgba.len(), batches.len());
    assert!(
        rgba[0].1.iter().any(|&v| {
            let a = v.to_bits() >> 24;
            a > 16 && a < 255
        }),
        "RGBA (Intensity) should encode varying intensity values into the alpha byte"
    );

    let loaded_ids: BTreeSet<u64> = batches.iter().map(|b| b.id).collect();
    let (bmin, bmax) = store.point_bounds();
    let center = [
        0.5 * (bmin[0] + bmax[0]),
        0.5 * (bmin[1] + bmax[1]),
        0.5 * (bmin[2] + bmax[2]),
    ];
    let h_scale = 2.0 / ((bmax[0] - bmin[0]).max(bmax[1] - bmin[1]).max(1.0) as f32);
    let view = PointViewQuery {
        camera: crate::plots::camera::OrbitCamera::default(),
        scene: SceneTransform {
            center,
            h_scale,
            v_exag: 1.0,
        },
        pixel_at_unit_distance: 0.0008,
    };
    let fields = Fields {
        color: "Z".to_owned(),
        size: None,
    };
    let delta = store
        .refine_for_view(&loaded_ids, &view, 500_000, &fields)
        .unwrap();
    assert!(!delta.added.is_empty());

    let hover = store.inspect_point(&refs[0], 0).unwrap();
    assert_eq!(hover.total_points, 20_843_576);
    assert!(hover.classification.is_some());
    assert!(hover.time.is_some());
}

#[test]
#[ignore = "Requires local dev/test-data/las_748_5654_1_th_2014-2019_2015_02.laz"]
fn inspect_dev_laz12_file() {
    let store =
        LasBlockStore::open("dev/test-data/las_748_5654_1_th_2014-2019_2015_02.laz").unwrap();
    let meta = store.inspect().unwrap();
    assert_eq!(meta.store_type, "LAZ");
    assert_eq!(store.header().point_format, 3);
    assert_eq!(store.header().point_count, 11_105_487);
    assert!(store.header().copc_info.is_none());
    // Its RGB is all zero, so the colour attributes are not offered.
    let attrs = meta.variables[0]
        .attributes
        .get("point_attributes")
        .unwrap();
    assert!(
        !attrs
            .split(',')
            .any(|a| matches!(a, "RGB" | "Red" | "Green" | "Blue"))
    );

    let table = store.chunk_table().unwrap();
    assert_eq!(table.len(), 223);

    let batches = store
        .load_initial_batches("Z", Some("Intensity"), 200_000)
        .unwrap();
    assert!(!batches.is_empty());
    assert!(batches[0].size.is_some());

    let refs: Vec<BatchRef> = batches.iter().map(BatchRef::of).collect();
    let hover = store.inspect_point(&refs[0], 0).unwrap();
    assert_eq!(hover.total_points, 11_105_487);
    assert!(hover.classification.is_some());

    // RGBA (Intensity) decodes cleanly.
    let rgba = store.reload_color(&refs, "RGBA (Intensity)").unwrap();
    assert_eq!(rgba.len(), batches.len());
    assert!(rgba[0].1.iter().any(|&v| {
        let a = v.to_bits() >> 24;
        a > 16 && a < 255
    }));
}
