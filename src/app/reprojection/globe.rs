//! The sphere's table (`plans/REPROJECTION_PLAN.md` phase 6): the sphere places
//! each data cell's corners on the globe in its vertex shader, so it reads the
//! other way from the heatmap: from the data's u/v to lon/lat
//! (`sphere.wgsl` `globe_lon_lat`).

use super::DataEdges;
use crate::data::crs::projection::Projection;

/// Nodes per side of the whole data's table.
pub(super) const NODES: usize = 257;
/// Nodes per side of a detail tile's table: built on the frame, like the
/// heatmap tile's (`tile.rs` `TILE_NODES`), so a quarter of the whole one's.
pub(super) const TILE_NODES: usize = 129;

/// A node with no lon/lat (a gap of an interrupted CRS): its latitude, out of
/// range, so a cell touching it is culled.
const OFF_GLOBE: f32 = 1000.0;

/// `n`² nodes over the data's u/v (rows from the north). `lon` holds `n`, then
/// each node's longitude; `lat` each node's latitude (radians), then one flag
/// per cell (1.0 where a corner has no lon/lat: the shader reads the nearest
/// node there rather than blending past a gap).
#[derive(Debug, Clone, PartialEq)]
pub struct GlobeTable {
    pub lon: Vec<f32>,
    pub lat: Vec<f32>,
}

impl GlobeTable {
    /// The lon/lat of the data within `edges`, through `projection`.
    pub fn new(projection: &Projection, edges: DataEdges) -> Self {
        Self::over(projection, edges, [0.0, 0.0, 1.0, 1.0], NODES)
    }

    /// Its `n`² nodes over `[u0, v0, u1, v1]` of the data's u/v only (a detail
    /// tile's cells).
    pub fn over(
        projection: &Projection,
        edges: DataEdges,
        [u0, v0, u1, v1]: [f64; 4],
        n: usize,
    ) -> Self {
        let last = (n - 1) as f64;
        let nodes = (0..n * n).map(|k| {
            let (s, t) = ((k % n) as f64 / last, (k / n) as f64 / last);
            let (u, v) = (u0 + s * (u1 - u0), v0 + t * (v1 - v0));
            let (x, y) = edges.xy(u, v);
            match projection.inverse(x, y) {
                Some((lon, lat)) => (lon.to_radians() as f32, lat.to_radians() as f32),
                None => (0.0, OFF_GLOBE),
            }
        });
        let (mut lon, mut lat): (Vec<f32>, Vec<f32>) = nodes.unzip();
        lon.insert(0, n as f32);
        let off = |k: usize| lat.get(k).is_none_or(|&l| l > 2.0);
        let flags: Vec<f32> = (0..(n - 1) * (n - 1))
            .map(|c| {
                let k = (c / (n - 1)) * n + c % (n - 1);
                let gap = [k, k + 1, k + n, k + n + 1].into_iter().any(off);
                f32::from(u8::from(gap))
            })
            .collect();
        lat.extend(flags);
        Self { lon, lat }
    }
}
