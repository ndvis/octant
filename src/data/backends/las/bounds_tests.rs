//! Tests for the read bounds: chunk sizes, chunk tables, hierarchy pages (and expanding only
//! the pages wanted), the decompressor a laszip item version picks, and COPC attribute sampling.

use std::sync::Arc;

use super::copc::{CopcHierarchy, HIERARCHY_ENTRY_SIZE, VoxelKey};
use super::decompress::{decompress_records, read_chunk_bytes};
use super::header::LasHeaderInfo;
use super::header_checks_tests::{copc_info_data, las14_with_vlrs, laszip_vlr_data};
use super::records::NodeRef;
use super::store::LasBlockStore;
use super::test_files::{MemSource, tiny_las12_format3};

fn tiny_header() -> LasHeaderInfo {
    LasHeaderInfo::read_from_source(&MemSource(tiny_las12_format3())).unwrap()
}

fn node(byte_size: u64, point_count: usize) -> NodeRef {
    NodeRef {
        offset: 0,
        byte_size,
        point_count,
        origin: [0.0; 3],
    }
}

/// A 32-byte hierarchy entry.
fn entry(key: [i32; 4], offset: u64, byte_size: i32, point_count: i32) -> Vec<u8> {
    let mut e: Vec<u8> = key.iter().flat_map(|v| v.to_le_bytes()).collect();
    e.extend_from_slice(&offset.to_le_bytes());
    e.extend_from_slice(&byte_size.to_le_bytes());
    e.extend_from_slice(&point_count.to_le_bytes());
    e
}

#[test]
fn a_chunk_is_bounded_before_its_bytes_are_read() {
    let (header, src) = (tiny_header(), MemSource(tiny_las12_format3()));
    let too_many = read_chunk_bytes(&src, &header, &node(10, (1 << 22) + 1));
    assert_eq!(
        too_many.unwrap_err(),
        "LAS/LAZ chunk claims 4194305 points, more than 4194304"
    );
    let too_big = read_chunk_bytes(&src, &header, &node(1 << 30, 4));
    assert_eq!(
        too_big.unwrap_err(),
        "LAS/LAZ chunk of 4 points claims 1073741824 bytes, more than 65808"
    );
    // Even with a huge record length and point count, the hard 128 MiB cap still holds.
    let mut wide_header = header.clone();
    wide_header.point_record_length = u16::MAX;
    let over_hard_cap = read_chunk_bytes(&src, &wide_header, &node((128 << 20) + 1, 10_000));
    assert_eq!(
        over_hard_cap.unwrap_err(),
        "LAS/LAZ chunk of 10000 points claims 134217729 bytes, more than 134217728"
    );
    assert_eq!(
        read_chunk_bytes(&src, &header, &node(8, 4)).unwrap().len(),
        8
    );
}

#[test]
fn the_chunk_table_read_stops_at_its_entries_and_the_evlrs() {
    let mut bytes = vec![0u8; 200];
    bytes[100..108].copy_from_slice(&[0, 0, 0, 0, 2, 0, 0, 0]); // version 0, two chunks
    let src = MemSource(bytes);
    let mut header = tiny_header();
    header.file_size = 200;
    // Two chunks ask for 8 + 32 + 1024 bytes: the file's end comes first.
    let table = super::chunks::read_table_bytes(&src, &header, 100).unwrap();
    assert_eq!(table.len(), 8 + 100);
    assert_eq!(table[..8], 8i64.to_le_bytes());
    assert_eq!(table[8..16], [0, 0, 0, 0, 2, 0, 0, 0]);
    header.evlr_start = Some(120);
    let table = super::chunks::read_table_bytes(&src, &header, 100).unwrap();
    assert_eq!(table.len(), 8 + 20);
}

#[test]
fn an_unknown_laz_item_version_is_refused() {
    let mut laszip = laszip_vlr_data();
    laszip[38..40].copy_from_slice(&5u16.to_le_bytes()); // first item's version
    let file = las14_with_vlrs(true, &[("laszip encoded", 22204, laszip)], &[]);
    let header = LasHeaderInfo::read_from_source(&MemSource(file)).unwrap();
    let all = laz::DecompressionSelection::all();
    assert_eq!(
        decompress_records(&header, &[0u8; 64], 1, all).unwrap_err(),
        "Unsupported LAZ item version Some(5)"
    );
}

#[test]
fn an_oversized_hierarchy_page_is_refused() {
    let mut hier = CopcHierarchy::default();
    let src = MemSource(vec![0u8; 64]);
    assert_eq!(
        hier.load_page(&src, 0, (64 << 20) + 32).unwrap_err(),
        "COPC hierarchy page of 67108896 bytes is larger than 67108864"
    );
}

#[test]
fn only_the_wanted_hierarchy_pages_are_expanded() {
    let mut bytes = [
        entry([1, 0, 0, 0], 64, 32, -1),
        entry([1, 1, 0, 0], 96, 32, -1),
        entry([1, 0, 0, 0], 1000, 10, 5),
        entry([1, 1, 0, 0], 2000, 10, 5),
    ]
    .concat();
    bytes.resize(4 * HIERARCHY_ENTRY_SIZE, 0);
    let src = MemSource(bytes);
    let mut hier = CopcHierarchy::default();
    hier.load_page(&src, 0, 64).unwrap();
    hier.expand_pages_where(&src, |e| e.key.x == 0).unwrap();
    let key = |x| VoxelKey {
        level: 1,
        x,
        y: 0,
        z: 0,
    };
    assert_eq!(hier.nodes.keys().copied().collect::<Vec<_>>(), vec![key(0)]);
    let pending: Vec<VoxelKey> = hier.pending_pages.keys().copied().collect();
    assert_eq!(pending, vec![key(1)]);
}

#[test]
fn copc_attributes_are_sampled_from_the_root_node() {
    let laszip = laszip_vlr_data();
    let page_at = (375 + 54 + 160 + 54 + laszip.len()) as u64;
    // Root and a child node; the root's byte size is refused, so sampling falls back quietly.
    let page = [
        entry([0, 0, 0, 0], 0, 1_000_000, 5),
        entry([1, 0, 0, 0], 0, 10, 5),
    ]
    .concat();
    let vlrs = [
        ("copc", 1, copc_info_data(10.0, (page_at, 64))),
        ("laszip encoded", 22204, laszip),
    ];
    let file = las14_with_vlrs(true, &vlrs, &page);
    let store = LasBlockStore::from_source(Arc::new(MemSource(file)), "c.copc.laz").unwrap();
    let nodes = super::presence::sample_nodes(&store).unwrap();
    let got: Vec<(u64, u64, usize)> = (nodes.iter())
        .map(|n| (n.offset, n.byte_size, n.point_count))
        .collect();
    assert_eq!(got, vec![(0, 1_000_000, 5)]);
}
