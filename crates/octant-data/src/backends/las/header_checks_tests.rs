//! Tests for the header and VLR checks: padded headers, missing or unchunked laszip VLRs,
//! unusable transforms, VLR counts, repeated Extra Bytes records and COPC octrees.

use std::sync::Arc;

use super::header::LasHeaderInfo;
use super::store::LasBlockStore;
use super::test_files::{MemSource, tiny_las12_format3, tiny_las14_format8_with_extra};

/// The error `bytes` fail to open with.
fn open_error(bytes: Vec<u8>) -> String {
    match LasBlockStore::from_source(Arc::new(MemSource(bytes)), "bad.las") {
        Ok(_) => "opened".into(),
        Err(e) => e.to_string(),
    }
}

/// One VLR: user id, record id and its data.
pub type TestVlr<'a> = (&'a str, u16, Vec<u8>);

/// A LAS 1.4 format 6 file (compressed when `compressed`) with `vlrs` and no points, then `tail`.
pub fn las14_with_vlrs(compressed: bool, vlrs: &[TestVlr], tail: &[u8]) -> Vec<u8> {
    let vlr_bytes: usize = vlrs.iter().map(|(_, _, d)| 54 + d.len()).sum();
    let header = las::raw::Header {
        version: las::Version::new(1, 4),
        header_size: 375,
        number_of_variable_length_records: vlrs.len() as u32,
        offset_to_point_data: 375 + vlr_bytes as u32,
        point_data_record_format: if compressed { 6 | 0x80 } else { 6 },
        point_data_record_length: 30,
        x_scale_factor: 0.01,
        y_scale_factor: 0.01,
        z_scale_factor: 0.01,
        ..Default::default()
    };
    let mut buf = Vec::new();
    header.write_to(&mut buf).unwrap();
    for (user_id, record_id, data) in vlrs {
        let mut vlr = las::raw::Vlr::default();
        vlr.user_id[..user_id.len()].copy_from_slice(user_id.as_bytes());
        vlr.record_id = *record_id;
        vlr.record_length_after_header = las::raw::vlr::RecordLength::Vlr(data.len() as u16);
        vlr.data = data.clone();
        vlr.write_to(&mut buf).unwrap();
    }
    buf.extend_from_slice(tail);
    buf
}

/// The laszip VLR of format 6 (layered, chunked).
pub fn laszip_vlr_data() -> Vec<u8> {
    let items = laz::LazItemRecordBuilder::default_for_point_format_id(6, 0).unwrap();
    let mut data = Vec::new();
    laz::LazVlr::from_laz_items(items)
        .write_to(&mut data)
        .unwrap();
    data
}

/// A COPC info VLR's data.
pub fn copc_info_data(halfsize: f64, root_hier: (u64, u64)) -> Vec<u8> {
    let mut data = vec![0u8; 160];
    data[24..32].copy_from_slice(&halfsize.to_le_bytes());
    data[32..40].copy_from_slice(&1.0f64.to_le_bytes());
    data[40..48].copy_from_slice(&root_hier.0.to_le_bytes());
    data[48..56].copy_from_slice(&root_hier.1.to_le_bytes());
    data
}

#[test]
fn a_header_longer_than_its_version_opens() {
    let mut bytes = tiny_las14_format8_with_extra();
    // Two bytes of padding after the 375-byte header: header size and point offset grow by 2.
    bytes.splice(375..375, [0u8, 0]);
    bytes[94..96].copy_from_slice(&377u16.to_le_bytes());
    let offset = u32::from_le_bytes([bytes[96], bytes[97], bytes[98], bytes[99]]) + 2;
    bytes[96..100].copy_from_slice(&offset.to_le_bytes());
    let header = LasHeaderInfo::read_from_source(&MemSource(bytes)).unwrap();
    assert_eq!(header.point_count, 2);
    assert_eq!(header.extra_dims.len(), 1);
}

#[test]
fn a_compressed_file_without_a_laszip_vlr_is_refused() {
    let mut bytes = tiny_las12_format3();
    bytes[104] |= 0x80;
    assert_eq!(
        open_error(bytes),
        "Compressed LAZ file has no readable laszip VLR"
    );
}

#[test]
fn an_unchunked_laz_file_is_refused() {
    let mut laszip = laszip_vlr_data();
    laszip[0..2].copy_from_slice(&1u16.to_le_bytes());
    let bytes = las14_with_vlrs(true, &[("laszip encoded", 22204, laszip)], &[]);
    assert_eq!(
        open_error(bytes),
        "Unsupported LAZ file: points are not compressed in chunks"
    );
}

#[test]
fn a_zero_scale_is_refused() {
    let mut bytes = tiny_las12_format3();
    bytes[131..139].copy_from_slice(&0.0f64.to_le_bytes());
    assert_eq!(
        open_error(bytes),
        "Invalid LAS scale factors [0.0, 0.01, 0.01]"
    );
}

#[test]
fn a_non_finite_bound_is_refused() {
    let mut bytes = tiny_las12_format3();
    // max_x, after the scales and offsets.
    bytes[179..187].copy_from_slice(&f64::NAN.to_le_bytes());
    assert_eq!(
        open_error(bytes),
        "LAS header offsets or bounds are not finite"
    );
}

#[test]
fn too_many_vlrs_are_refused() {
    let mut bytes = tiny_las12_format3();
    bytes[100..104].copy_from_slice(&70_000u32.to_le_bytes());
    assert_eq!(
        open_error(bytes),
        "LAS file lists 70000 VLRs, more than 65536"
    );
}

#[test]
fn only_the_first_extra_bytes_vlr_is_kept() {
    let record = |name: &[u8]| {
        let mut rec = vec![0u8; 192];
        rec[2] = 9; // f32
        rec[4..4 + name.len()].copy_from_slice(name);
        rec
    };
    let vlrs = [
        ("LASF_Spec", 4, record(b"First")),
        ("LASF_Spec", 4, record(b"Second")),
    ];
    let header = LasHeaderInfo::read_from_source(&MemSource(las14_with_vlrs(false, &vlrs, &[])));
    let names: Vec<String> = (header.unwrap().extra_dims.iter())
        .map(|d| d.name.clone())
        .collect();
    assert_eq!(names, vec!["First".to_string()]);
}

#[test]
fn a_copc_octree_without_size_is_refused() {
    let vlrs = [
        ("copc", 1, copc_info_data(0.0, (0, 32))),
        ("laszip encoded", 22204, laszip_vlr_data()),
    ];
    assert_eq!(
        open_error(las14_with_vlrs(true, &vlrs, &[])),
        "Invalid COPC octree: center [0.0, 0.0, 0.0], halfsize 0, spacing 1"
    );
}
