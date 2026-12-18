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
        display: None,
        geographic: false,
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
        display: None,
        geographic: false,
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
        display: None,
        geographic: false,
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

#[test]
fn data_window_bounds_the_data_under_a_view() {
    let r = utm_tile();
    // The whole quad holds the whole tile.
    assert_eq!(r.data_window((0.0, 1.0), (0.0, 1.0)), Some([(0.0, 1.0); 2]));
    // A small view: a window around the data under its centre, far smaller.
    let centre = r
        .data_uv((0.5, 0.5))
        .unwrap_or_else(|| panic!("no data uv"));
    let [u, v] = r
        .data_window((0.45, 0.55), (0.45, 0.55))
        .unwrap_or_else(|| panic!("no window"));
    let holds = |(lo, hi): (f64, f64), c: f32| lo < f64::from(c) && f64::from(c) < hi;
    assert!(
        holds(u, centre.0) && holds(v, centre.1),
        "{u:?} {v:?} {centre:?}"
    );
    assert!(u.1 - u.0 < 0.2 && v.1 - v.0 < 0.2, "{u:?} {v:?}");
    // Off the data (the quad's box is wider than the tile): nothing.
    assert_eq!(r.data_window((-0.5, -0.1), (0.0, 1.0)), None);
}

#[test]
fn a_tile_table_maps_its_box_onto_its_own_cells() {
    let r = utm_tile();
    let (lo, span) = (0.4_f32, 0.2_f32);
    let (quad, table) = r
        .tile_table([lo, lo, lo + span, lo + span])
        .unwrap_or_else(|| panic!("no tile table"));
    let centre = r
        .quad_uv((0.5, 0.5))
        .unwrap_or_else(|| panic!("no quad uv"));
    let inside = |t: f32, a: f32, b: f32| a < t && t < b;
    assert!(
        inside(centre.0, quad[0], quad[2]) && inside(centre.1, quad[1], quad[3]),
        "{quad:?} {centre:?}"
    );
    let (nx, ny) = (table.nx as usize, table.ny as usize);
    for (i, j) in [(0, 0), (nx / 2, ny / 3), (nx - 1, ny - 1)] {
        let t = (i as f32 / (nx - 1) as f32, j as f32 / (ny - 1) as f32);
        let q = (
            quad[0] + t.0 * (quad[2] - quad[0]),
            quad[1] + t.1 * (quad[3] - quad[1]),
        );
        let (u, v) = r.data_uv(q).unwrap_or_else(|| panic!("no data uv"));
        let want = ((u - lo) / span, (v - lo) / span);
        let node = (table.u[j * nx + i], table.v[j * nx + i]);
        assert!(
            (node.0 - want.0).abs() < 1e-3 && (node.1 - want.1).abs() < 1e-3,
            "node {i},{j}: {node:?} vs {want:?}"
        );
    }
}

#[test]
fn polar_detail_tile_reaches_the_pole_on_the_quad() {
    // Goode Homolosine with the -60° Antarctic pole inside the tile and y starting
    // below the pole so no 17x17 sample row lands on it (pad alone falls short of -90°).
    let igh = "+proj=igh +lon_0=0 +x_0=0 +y_0=0 +ellps=WGS84 +units=m +no_defs";
    let p = Projection::from_proj4(igh).unwrap_or_else(|| panic!("no igh"));
    let (px, py) = p
        .forward(-60.0, -90.0)
        .unwrap_or_else(|| panic!("no south pole"));
    let key = ReprojectionKey {
        proj4: igh.into(),
        edges: DataEdges {
            left: px - 500_000.0,
            right: px + 600_000.0,
            top: py + 500_000.0,
            bottom: py - 310_000.0,
        },
        display: None,
        geographic: false,
    };
    let r = Reprojection::build(key, [32, 32]).unwrap_or_else(|| panic!("no igh reprojection"));
    assert_eq!(r.bounds.lat[0], -90.0);
    let (quad, _) = r
        .tile_table([0.0, 0.0, 1.0, 1.0])
        .unwrap_or_else(|| panic!("no igh polar tile table"));
    assert_eq!(quad[3], 1.0);
}

#[test]
fn the_globe_table_holds_each_nodes_lon_lat_in_radians() {
    use super::globe::NODES as N;
    let r = utm_tile();
    let Some(globe) = r.globe.as_ref() else {
        panic!("no globe table for projected data in lon/lat");
    };
    let cells = (N - 1) * (N - 1);
    assert_eq!(
        (globe.lon.len(), globe.lat.len()),
        (1 + N * N, N * N + cells)
    );
    assert_eq!(globe.lon[0], N as f32);
    // UTM has no gaps: every cell is blended.
    assert!(globe.lat[N * N..].iter().all(|&f| f == 0.0));
    for (i, j) in [(0, 0), (N / 2, N / 3), (N - 1, N - 1)] {
        let uv = (i as f64 / (N - 1) as f64, j as f64 / (N - 1) as f64);
        let (lon, lat) = r.lon_lat_at(uv).unwrap_or_else(|| panic!("no lon/lat"));
        let k = j * N + i;
        let node = (globe.lon[k + 1], globe.lat[k]);
        let want = (lon.to_radians() as f32, lat.to_radians() as f32);
        assert!(
            (node.0 - want.0).abs() < 1e-6 && (node.1 - want.1).abs() < 1e-6,
            "node {i},{j}: {node:?} vs {want:?}"
        );
        // And back: the exact mapping returns the node's u/v.
        let back = r
            .data_uv_at((lon, lat))
            .unwrap_or_else(|| panic!("no data uv"));
        assert!((back.0 - uv.0).abs() < 1e-6 && (back.1 - uv.1).abs() < 1e-6);
    }
}

#[test]
fn the_globe_table_marks_gaps_past_the_poles() {
    // Goode's gaps (the South Atlantic cut at 20°W, south of the equator).
    let igh = "+proj=igh +lon_0=0 +x_0=0 +y_0=0 +ellps=WGS84 +units=m +no_defs";
    let edges = DataEdges {
        left: -20_037_508.0,
        right: 20_037_508.0,
        top: 8_683_260.0,
        bottom: -8_683_260.0,
    };
    let p = Projection::from_proj4(igh).unwrap_or_else(|| panic!("no igh"));
    let globe = super::GlobeTable::new(&p, edges);
    let n = super::globe::NODES;
    let (nodes, flags) = globe.lat.split_at(n * n);
    let gaps = nodes.iter().filter(|&&l| l > 2.0).count();
    let total = nodes.len();
    assert!(gaps > total / 20 && gaps < total / 2, "{gaps} of {total}");
    assert!(
        nodes
            .iter()
            .all(|&l| l > 2.0 || l.abs() <= std::f32::consts::FRAC_PI_2 + 1e-6)
    );
    // A cell is read nearest exactly when a corner is in a gap.
    for (c, &flag) in flags.iter().enumerate() {
        let k = (c / (n - 1)) * n + c % (n - 1);
        let gap = [k, k + 1, k + n, k + n + 1].iter().any(|&k| nodes[k] > 2.0);
        assert_eq!(flag, f32::from(u8::from(gap)), "cell {c}");
    }
}

#[test]
fn a_tile_globe_table_spans_its_window() {
    use super::globe::TILE_NODES as N;
    let r = utm_tile();
    let window = [0.25_f32, 0.5, 0.75, 0.625];
    let globe = r.tile_globe(window);
    let corners = [(0, (0.25, 0.5)), (N * N - 1, (0.75, 0.625))];
    for (k, uv) in corners {
        let (lon, lat) = r.lon_lat_at(uv).unwrap_or_else(|| panic!("no lon/lat"));
        let node = (globe.lon[k + 1], globe.lat[k]);
        let want = (lon.to_radians() as f32, lat.to_radians() as f32);
        assert!(
            (node.0 - want.0).abs() < 1e-6 && (node.1 - want.1).abs() < 1e-6,
            "{k}: {node:?} vs {want:?}"
        );
    }
}
