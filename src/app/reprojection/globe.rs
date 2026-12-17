//! The sphere's table (`plans/REPROJECTION_PLAN.md` phase 6): the sphere places
//! each data cell's corners on the globe in its vertex shader, so it reads the
//! other way from the heatmap: from the data's u/v to lon/lat
//! (`sphere.wgsl` `globe_lon_lat`).

use super::DataEdges;
use crate::data::crs::projection::Projection;
use crate::plots::SPHERE_TABLE_NODES as NODES;

/// A node with no lon/lat (a gap of an interrupted CRS): its latitude, out of
/// range, so a cell touching it is culled.
const OFF_GLOBE: f32 = 1000.0;

/// `NODES`² nodes over the data's u/v (rows from the north): each node's
/// longitude and latitude in radians.
#[derive(Debug, Clone, PartialEq)]
pub struct GlobeTable {
    pub lon: Vec<f32>,
    pub lat: Vec<f32>,
}

impl GlobeTable {
    /// The lon/lat of the data within `edges`, through `projection`.
    pub fn new(projection: &Projection, edges: DataEdges) -> Self {
        Self::over(projection, edges, [0.0, 0.0, 1.0, 1.0])
    }

    /// Its nodes over `[u0, v0, u1, v1]` of the data's u/v only (a detail
    /// tile's cells).
    pub fn over(projection: &Projection, edges: DataEdges, [u0, v0, u1, v1]: [f64; 4]) -> Self {
        let last = (NODES - 1) as f64;
        let (lon, lat) = (0..NODES * NODES)
            .map(|k| {
                let (s, t) = ((k % NODES) as f64 / last, (k / NODES) as f64 / last);
                let (u, v) = (u0 + s * (u1 - u0), v0 + t * (v1 - v0));
                let (x, y) = edges.xy(u, v);
                match projection.inverse(x, y) {
                    Some((lon, lat)) => (lon.to_radians() as f32, lat.to_radians() as f32),
                    None => (0.0, OFF_GLOBE),
                }
            })
            .unzip();
        Self { lon, lat }
    }
}
