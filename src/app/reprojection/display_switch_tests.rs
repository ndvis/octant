//! Switching displays: what a reprojection keeps (its lon/lat table, the
//! heatmap renderer) and what it builds again (the sphere's globe table,
//! zoomed tables composed in f64).

use super::display_tests::{ERA5, ROBINSON_150, close, era5_in, heatmap_with_dims};
use super::{DataEdges, DisplayProjection as D, Reprojection, ReprojectionKey};

/// `r` moved to the display `display` names (a proj string, `None` for
/// lon/lat), its lon/lat table kept (`Reprojection::with_display`).
pub(super) fn moved_to(r: &Reprojection, display: Option<std::sync::Arc<str>>) -> Reprojection {
    let key = ReprojectionKey {
        display,
        ..r.key.clone()
    };
    r.with_display(&key)
        .unwrap_or_else(|| panic!("{:?}: table not kept", key.display))
}

/// The orthographic display centred on `lon`, `lat`, as a key's display.
pub(super) fn ortho_at(lon: f64, lat: f64) -> Option<std::sync::Arc<str>> {
    Some(super::OrthoCentre::new(lon, lat).proj4)
}

#[test]
fn switching_between_gpu_displays_builds_no_table() {
    let r = era5_in(&D::EqualEarth);
    for display in [D::Robinson, D::Mollweide, D::LonLat] {
        let moved = moved_to(&r, display.proj4());
        assert!(
            std::sync::Arc::ptr_eq(&moved.table.u, &r.table.u),
            "{display:?}"
        );
        assert_eq!(moved.bounds, era5_in(&display).bounds, "{display:?}");
    }
    // Other data, or a display composed on the CPU, is built again.
    let other = ReprojectionKey {
        edges: DataEdges { top: 80.0, ..ERA5 },
        ..r.key.clone()
    };
    assert!(r.with_display(&other).is_none());
    let custom = ReprojectionKey {
        display: Some(ROBINSON_150.into()),
        ..r.key.clone()
    };
    assert!(r.with_display(&custom).is_none());
}

/// A display no shader draws: composed into the table on the CPU.

#[test]
fn leaving_a_preset_for_the_sphere_s_key_builds_its_globe() {
    // Projected data in Robinson has no globe table; lon/lat is the sphere's key.
    let key = ReprojectionKey {
        proj4: "+proj=utm +zone=36 +datum=WGS84 +units=m +no_defs".into(),
        edges: DataEdges {
            left: 300_000.0,
            right: 409_800.0,
            top: 5_600_040.0,
            bottom: 5_490_240.0,
        },
        display: D::Robinson.proj4(),
        geographic: false,
    };
    let r = Reprojection::build(key, [32, 32]).unwrap_or_else(|| panic!("no reprojection"));
    assert!(r.globe.is_none());
    let lon_lat = ReprojectionKey {
        display: None,
        ..r.key.clone()
    };
    assert!(r.with_display(&lon_lat).is_none());
}

#[test]
fn a_preset_builds_no_globe_table() {
    // Only the sphere reads it, and it never asks for a display.
    assert!(era5_in(&D::EqualEarth).globe.is_none());
}

#[test]
fn zoomed_tables_are_composed_in_f64_under_a_gpu_display() {
    // The shader's f32 inverse drifts by metres; a zoomed view reads nodes
    // composed on the CPU instead, straight over its part of the quad.
    let r = era5_in(&D::Robinson);
    let quad = [0.4_f32, 0.3, 0.45, 0.35];
    let t = r
        .table_over(quad, ERA5)
        .unwrap_or_else(|| panic!("no table"));
    assert_eq!(t.display, crate::plots::QuadDisplay::default());
    let (nx, ny) = (t.nx as usize, t.ny as usize);
    for (i, j) in [(0, 0), (nx / 2, ny / 3), (nx - 1, ny - 1)] {
        let at = |a: f32, b: f32, k: usize, n: usize| a + (b - a) * k as f32 / (n - 1) as f32;
        let q = (at(quad[0], quad[2], i, nx), at(quad[1], quad[3], j, ny));
        let node = (t.u[j * nx + i], t.v[j * nx + i]);
        let exact = r.data_uv(q);
        assert!(
            exact.is_some_and(|e| close(node, e, 1e-5)),
            "{i},{j}: {node:?} vs {exact:?}"
        );
    }
}

#[test]
fn switching_gpu_displays_keeps_the_heatmap_renderer() {
    // Its data and lon/lat table stay uploaded: only the display uniform changes.
    let Some(rs) = crate::app::test_support::render_state() else {
        eprintln!("SKIPPED switching_gpu_displays_keeps_the_heatmap_renderer: no GPU device");
        return;
    };
    let mut app = heatmap_with_dims(["lat", "lon"]);
    let r = era5_in(&D::EqualEarth);
    let Some(matrix) = app.layers.base.data.matrix.as_ref() else {
        panic!("no matrix");
    };
    let heatmap = std::sync::Arc::new(super::heatmap_for(&rs, matrix, Some(&r)));
    let robinson = moved_to(&r, D::Robinson.proj4());
    app.layers.base.renderers.heatmap = Some(std::sync::Arc::clone(&heatmap));
    app.layers.base.data.reprojection.ready = Some(std::sync::Arc::new(robinson));
    app.wgpu_render_state = Some(rs);
    app.switch_base_display();
    let kept = app.layers.base.renderers.heatmap.as_ref();
    assert!(kept.is_some_and(|h| std::sync::Arc::ptr_eq(h, &heatmap)));
}
