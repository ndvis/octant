use super::poll::advance;
use super::{DataEdges, DisplayTable, Reprojection, ReprojectionKey, ReprojectionSlot};
use crate::data::crs::lut::{GeoBounds, SourceLut};
use crate::data::crs::projection::Projection;

/// A Sentinel-2 tile in UTM 36N, 10 m cells.
const UTM36N: &str = "+proj=utm +zone=36 +datum=WGS84 +units=m +no_defs";
const TILE: DataEdges = DataEdges {
    left: 300_000.0,
    right: 409_800.0,
    top: 5_600_040.0,
    bottom: 5_490_240.0,
};

fn utm_tile() -> Reprojection {
    let key = ReprojectionKey {
        proj4: UTM36N.into(),
        edges: TILE,
    };
    Reprojection::build(key, [64, 32]).unwrap_or_else(|| panic!("no reprojection"))
}

#[test]
fn edges_put_north_west_at_the_origin() {
    assert_eq!(TILE.uv(300_000.0, 5_600_040.0), (0.0, 0.0));
    assert_eq!(TILE.uv(409_800.0, 5_490_240.0), (1.0, 1.0));
    assert_eq!(TILE.xy(0.5, 0.5), (354_900.0, 5_545_140.0));
}

#[test]
fn table_holds_data_uv_then_cell_flags() {
    // Orthographic: the far hemisphere is off the CRS.
    let p = Projection::from_proj4("+proj=ortho +lat_0=0 +lon_0=0 +ellps=WGS84")
        .unwrap_or_else(|| panic!("no projection"));
    let globe = GeoBounds {
        lon: [-180.0, 180.0],
        lat: [-90.0, 90.0],
    };
    let lut = SourceLut::build(&p, globe, 7, 5).unwrap_or_else(|| panic!("no lut"));
    let r = 6_378_137.0;
    let edges = DataEdges {
        left: -r,
        right: r,
        top: r,
        bottom: -r,
    };
    let table = DisplayTable::new(&lut, edges).unwrap_or_else(|| panic!("no table"));
    assert_eq!((table.nx, table.ny), (7, 5));
    assert_eq!((table.u.len(), table.v.len()), (35, 35 + 24));
    // Equator row (2): lon -180, -120 off the CRS; lon 0 at the data's centre.
    let row = |i: usize| (table.u[2 * 7 + i], table.v[2 * 7 + i]);
    assert_eq!(row(0), (-2.0, -2.0));
    assert_eq!(row(1), (-2.0, -2.0));
    assert!((row(3).0 - 0.5).abs() < 1e-6 && (row(3).1 - 0.5).abs() < 1e-6);
    let flags: Vec<f32> = lut.nearest.iter().map(|&f| f32::from(f)).collect();
    assert_eq!(&table.v[35..], flags.as_slice());
}

#[test]
fn hover_maps_the_quad_to_the_data_and_back() {
    let r = utm_tile();
    // The quad spans the tile's lon/lat box, a little wider than the tile.
    assert!(
        r.bounds.lon[0] > 30.0 && r.bounds.lon[1] < 32.0,
        "{:?}",
        r.bounds
    );
    let centre = r
        .data_uv((0.5, 0.5))
        .unwrap_or_else(|| panic!("no data uv"));
    assert!(
        (0.3..0.7).contains(&centre.0) && (0.3..0.7).contains(&centre.1),
        "{centre:?}"
    );
    for data in [(0.25, 0.25), (0.5, 0.5), (0.9, 0.1)] {
        let quad = r.quad_uv(data).unwrap_or_else(|| panic!("no quad uv"));
        let back = r.data_uv(quad).unwrap_or_else(|| panic!("no data uv"));
        assert!(
            (back.0 - data.0).abs() < 1e-5 && (back.1 - data.1).abs() < 1e-5,
            "{data:?} → {quad:?} → {back:?}"
        );
    }
}

#[test]
fn table_agrees_with_the_exact_mapping_at_its_nodes() {
    let r = utm_tile();
    let (nx, ny) = (r.table.nx as usize, r.table.ny as usize);
    for (i, j) in [(0, 0), (nx - 1, 0), (17, 11), (nx - 1, ny - 1)] {
        let quad = (i as f32 / (nx - 1) as f32, j as f32 / (ny - 1) as f32);
        let exact = r.data_uv(quad).unwrap_or_else(|| panic!("no data uv"));
        let node = (r.table.u[j * nx + i], r.table.v[j * nx + i]);
        assert!(
            (node.0 - exact.0).abs() < 1e-5 && (node.1 - exact.1).abs() < 1e-5,
            "node {i},{j}: {node:?} vs {exact:?}"
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn advance_builds_caches_ready_and_remembers_failures() {
    let ctx = egui::Context::default();
    let mut slot = ReprojectionSlot::default();
    let ok_key = ReprojectionKey {
        proj4: UTM36N.into(),
        edges: TILE,
    };
    // First call spawns a background build.
    assert!(!advance(&mut slot, ok_key.clone(), &ctx));
    assert!(slot.ready.is_none());
    assert!(slot.pending.is_some());
    // Poll until the background build finishes.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !advance(&mut slot, ok_key.clone(), &ctx) {
        assert!(std::time::Instant::now() < deadline, "build timed out");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(slot.ready.as_ref().map(|r| &r.key), Some(&ok_key));
    assert!(slot.pending.is_none());

    // Invalid proj4 fails once and is cached so it does not re-spawn.
    let bad_key = ReprojectionKey {
        proj4: "+proj=not_a_real_projection".into(),
        edges: TILE,
    };
    slot.ready = None;
    assert!(!advance(&mut slot, bad_key.clone(), &ctx));
    assert!(slot.pending.is_some());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while slot.pending.is_some() {
        assert!(!advance(&mut slot, bad_key.clone(), &ctx));
        assert!(std::time::Instant::now() < deadline, "bad build timed out");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(slot.ready.is_none());
    assert_eq!(slot.failed.as_ref(), Some(&bad_key));
    // Calling again with the failed key does not spawn another build.
    assert!(!advance(&mut slot, bad_key, &ctx));
    assert!(slot.pending.is_none());
}
