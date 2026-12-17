//! The surface's table and display (`surface.rs`).

use std::sync::Arc;

use super::surface::plane_table;
use super::{
    DataEdges, DisplayProjection as D, GlobeTable, Mapping, Reprojection, ReprojectionKey,
};
use crate::plots::SurfaceDisplay;
use crate::plots::display_projection::GpuDisplay;

/// Europe in LAEA (EPSG:3035).
const LAEA: &str =
    "+proj=laea +lat_0=52 +lon_0=10 +x_0=4321000 +y_0=3210000 +ellps=GRS80 +units=m +no_defs";
const EUROPE: DataEdges = DataEdges {
    left: 2_500_000.0,
    right: 7_500_000.0,
    top: 5_500_000.0,
    bottom: 1_500_000.0,
};
const SINUSOIDAL: &str = "+proj=sinu +R=6378137 +units=m +no_defs";

fn key(display: Option<Arc<str>>) -> ReprojectionKey {
    ReprojectionKey {
        proj4: LAEA.into(),
        edges: EUROPE,
        display,
        geographic: false,
    }
}

fn europe_in(display: Option<Arc<str>>) -> Reprojection {
    Reprojection::build(key(display), [64, 32]).unwrap_or_else(|| panic!("no reprojection"))
}

/// The box's corners as the shader reads them: left, top, right, bottom.
fn corners(r: &Reprojection) -> [f32; 4] {
    let b = r.bounds;
    [b.lon[0], b.lat[1], b.lon[1], b.lat[0]].map(|v| v as f32)
}

#[test]
fn a_preset_display_places_the_surface_through_the_shaders() {
    let r = europe_in(D::Robinson.proj4());
    let d = r.surface_display();
    assert_eq!(d.kind, GpuDisplay::Robinson.kind());
    assert_eq!(d.display_box, corners(&r));
    assert_eq!(r.plane, None);
    assert!(std::ptr::eq(r.surface_table(), &r.globe));
}

#[test]
fn a_lon_lat_display_is_kind_zero_in_degrees() {
    let r = europe_in(None);
    let d = r.surface_display();
    assert_eq!((d.kind, d.centre), (0, [0.0; 2]));
    assert_eq!(d.display_box, corners(&r));
    // Europe's west edge lies west of Greenwich, its east past 30°E.
    assert!(d.display_box[0] < 0.0 && d.display_box[2] > 30.0, "{d:?}");
}

#[test]
fn a_display_only_the_cpu_projects_gets_a_table_of_its_x_y() {
    let r = europe_in(Some(SINUSOIDAL.into()));
    assert_eq!(r.surface_display().kind, SurfaceDisplay::PLANE);
    let Some(plane) = r.plane.as_ref() else {
        panic!("no plane table");
    };
    assert!(std::ptr::eq(r.surface_table(), plane));
    // The table's middle node, placed in the box as the shader does, is the
    // quad's point over the same u/v.
    let n = crate::plots::SPHERE_TABLE_NODES;
    let k = (n / 2) * n + n / 2;
    let [left, top, right, bottom] = corners(&r);
    let q = (
        (plane.lon[k] - left) / (right - left),
        (top - plane.lat[k]) / (top - bottom),
    );
    let Some(quad) = r.quad_uv((0.5, 0.5)) else {
        panic!("no quad point");
    };
    assert!(
        (q.0 - quad.0).abs() < 1e-4 && (q.1 - quad.1).abs() < 1e-4,
        "{q:?} {quad:?}"
    );
}

#[test]
fn a_node_without_lon_lat_lands_far_off_the_plane() {
    let Some(mapping) = Mapping::new(&key(Some(SINUSOIDAL.into()))) else {
        panic!("no mapping");
    };
    let globe = GlobeTable {
        lon: vec![0.0, 0.0],
        lat: vec![0.0, 1000.0],
    };
    let plane = plane_table(&mapping, &globe);
    assert_eq!(plane.lon, vec![0.0, 0.0]);
    assert_eq!(plane.lat, vec![0.0, 1e30]);
}

#[test]
fn coastlines_over_the_surface_are_projected_here_only_for_a_cpu_display() {
    // Two points around Berlin, then a break (NaN), a lone point.
    let verts = [13.0, 52.0, 14.0, 52.5, f32::NAN, f32::NAN, 2.0, 48.0];
    assert_eq!(
        europe_in(D::Robinson.proj4()).surface_coastlines(&verts),
        None
    );
    let r = europe_in(Some(SINUSOIDAL.into()));
    let Some(line) = r.surface_coastlines(&verts) else {
        panic!("no projected coastlines");
    };
    let at = |lon, lat| {
        r.mapping
            .from_lon_lat(lon, lat)
            .map(|(x, y)| [x as f32, y as f32])
    };
    let (Some(a), Some(b)) = (at(13.0, 52.0), at(14.0, 52.5)) else {
        panic!("no display x/y");
    };
    assert_eq!(line, [a, b].concat());
}
