//! Unit tests for the LAS / LAZ / COPC backend.

use std::sync::Arc;

use crate::data::blocks::BlockStore;
use crate::data::slice_request::{DimensionSelection, SliceRequest};

use super::attributes::GpsTimeKind;
use super::classes::asprs_class_name;
use super::store::LasBlockStore;
use super::test_files::{MemSource, tiny_las12_format3, tiny_las14_format8_with_extra};

#[test]
fn inspect_tiny_las12_format3() {
    let bytes = tiny_las12_format3();
    let store = LasBlockStore::from_source(Arc::new(MemSource(bytes)), "tiny12.las").unwrap();
    let meta = store.inspect().unwrap();

    assert_eq!(meta.store_type, "LAS");
    assert_eq!(meta.variables.len(), 1);
    let pts = &meta.variables[0];
    assert_eq!(pts.name, "Points(x,y,z)");
    assert_eq!(pts.shape, vec![4]);
    assert_eq!(pts.dimension_names, vec!["point"]);
    assert_eq!(pts.units.as_deref(), Some("m"));
    assert_eq!(
        pts.attributes.get("crs_wkt").map(String::as_str),
        Some("PROJCS[\"WGS 84 / UTM zone 32N\",UNIT[\"metre\",1],AUTHORITY[\"EPSG\",\"32632\"]]")
    );
    assert!(
        pts.attributes
            .get("flag_meanings")
            .unwrap()
            .contains("Overlap")
    );
    let attrs: Vec<&str> = pts
        .attributes
        .get("point_attributes")
        .unwrap()
        .split(',')
        .collect();
    assert_eq!(attrs[0], "Z");
    assert!(attrs.contains(&"Classification"));
    assert!(attrs.contains(&"Intensity"));
    assert!(attrs.contains(&"ScanAngleRank"));
    assert!(!attrs.contains(&"ScanAngle"));
    assert!(!attrs.contains(&"Overlap"));
    assert!(!attrs.contains(&"Infrared"));
    // Zero in every point: not offered.
    assert!(!attrs.contains(&"ScanDirectionFlag"));
    assert!(!attrs.contains(&"Synthetic"));
    assert!(attrs.contains(&"UserData"));
    assert!(attrs.contains(&"GpsTime"));
    assert!(attrs.contains(&"Red"));
    assert!(attrs.contains(&"Green"));
    assert!(attrs.contains(&"Blue"));

    // Fetch Classification block and verify exact values.
    let req = SliceRequest::new("Classification", vec![DimensionSelection::range(0, 4)]);
    let block = store.fetch_block(&req).unwrap();
    assert_eq!(block.values.as_ref(), &[2.0, 5.0, 6.0, 9.0]);
}

#[test]
fn inspect_tiny_las14_format8_with_extra_bytes() {
    let bytes = tiny_las14_format8_with_extra();
    let store = LasBlockStore::from_source(Arc::new(MemSource(bytes)), "tiny14.las").unwrap();
    let meta = store.inspect().unwrap();

    assert_eq!(store.header().point_count, 2);
    assert_eq!(store.header().gps_time_kind, GpsTimeKind::AdjustedStandard);
    assert_eq!(meta.variables.len(), 1);

    let pts = &meta.variables[0];
    let attrs: Vec<&str> = pts
        .attributes
        .get("point_attributes")
        .unwrap()
        .split(',')
        .collect();
    assert!(attrs.contains(&"ScanAngle"));
    // The format has them, but every point holds 0.
    assert!(!attrs.contains(&"Overlap"));
    assert!(!attrs.contains(&"ScannerChannel"));
    assert!(!attrs.contains(&"UserData"));
    assert!(attrs.contains(&"RGB"));
    assert!(attrs.contains(&"Infrared"));
    assert!(attrs.contains(&"EchoWidth"));
    assert!(
        pts.attributes
            .get("extra_dimensions")
            .unwrap()
            .contains("EchoWidth")
    );

    // Point 0: 4.0 * 0.5 + 1.0 = 3.0; Point 1: no_data (-9999.0) -> NaN.
    let req = SliceRequest::new("EchoWidth", vec![DimensionSelection::range(0, 2)]);
    let block = store.fetch_block(&req).unwrap();
    assert_eq!(block.values.len(), 2);
    assert_eq!(block.values[0], 3.0);
    assert!(block.values[1].is_nan());
}

#[test]
fn gps_time_kind_overrides_wrong_header_bit() {
    // COPC test file sets global_encoding = 0x0010 (bit 0 = 0, week time) but values > 604800.
    assert_eq!(
        GpsTimeKind::detect(0x0010, Some(394_527_001.0)),
        GpsTimeKind::AdjustedStandard
    );
    assert_eq!(
        GpsTimeKind::detect(0x0000, Some(100_000.0)),
        GpsTimeKind::WeekSeconds
    );
}

#[test]
fn asprs_class_tables_differ_by_format() {
    assert_eq!(asprs_class_name(3, 12), Some("Overlap"));
    assert_eq!(asprs_class_name(3, 8), Some("Model Key-point"));
    assert_eq!(asprs_class_name(8, 12), Some("Reserved"));
    assert_eq!(asprs_class_name(8, 21), Some("Snow"));
}

#[test]
fn a_header_claiming_more_points_than_the_file_holds_reads_only_those() {
    let mut bytes = tiny_las12_format3();
    // Legacy point count (LAS 1.2 header offset 107): two billion, in a four-point file.
    bytes[107..111].copy_from_slice(&2_000_000_000u32.to_le_bytes());
    let store = LasBlockStore::from_source(Arc::new(MemSource(bytes)), "huge.las").unwrap();
    let spans = store.chunk_table().unwrap();
    let points: u64 = spans.iter().map(|s| s.point_count).sum();
    assert_eq!(points, 4);
}
