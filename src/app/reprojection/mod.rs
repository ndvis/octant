//! The base layer's heatmap drawn in lon/lat, where the coastlines are, when its
//! data is in a projected CRS (`plans/REPROJECTION_PLAN.md`, phase 3): the quad
//! spans the data's lon/lat box and each fragment reads its cell through a table
//! (`table.rs`, `quad.wgsl` `table_uv`), so values are never resampled.
//!
//! A multiscale plot's detail tiles (`app::detail`) each draw through a small
//! table of their own over the part of the quad they cover (`tile.rs`), their
//! window on the plotted level's u/v found from the view (`data_window`).
//!
//! shortcut: base layer only (overlays and their tiles keep drawing on the base's
//! quad), no `MatrixPyramid` (one huge level); overlays are phase 9.

mod display;
mod globe;
mod poll;
mod table;
#[cfg(test)]
mod table_tests;
mod tile;
mod view;
#[cfg(test)]
mod view_tests;

use std::sync::{Arc, mpsc};

use crate::data::crs::lut::{GeoBounds, SourceLut};
use crate::data::crs::projection::Projection;

pub use display::DisplayProjection;
pub use globe::GlobeTable;
pub(crate) use poll::{coastline_for, heatmap_for, sphere_for};
pub use table::{DataEdges, DisplayTable};
pub(crate) use tile::sync_detail_heatmap;

/// Nodes of the table.
#[cfg(not(target_arch = "wasm32"))]
const NODES: [usize; 2] = SourceLut::NODES;
/// shortcut: the browser builds the table on the UI thread (`spawn_background`
/// runs inline there), so a quarter of the nodes (about 60 ms); build it in the
/// data worker, at full size, with the zoomed-in tables of phase 5.
#[cfg(target_arch = "wasm32")]
const NODES: [usize; 2] = [512, 256];

/// Points per side sampled for the data window under a view (`data_window`).
const WINDOW_SAMPLES: usize = 17;

/// What a reprojection is built from: the CRS and the plotted data's edges.
#[derive(Debug, Clone, PartialEq)]
pub struct ReprojectionKey {
    pub proj4: Arc<str>,
    pub edges: DataEdges,
}

/// A heatmap's way into lon/lat.
pub struct Reprojection {
    pub key: ReprojectionKey,
    pub projection: Projection,
    /// The lon/lat box the quad spans.
    pub bounds: GeoBounds,
    pub table: DisplayTable,
    /// The sphere's table, from the data's u/v to lon/lat.
    pub globe: GlobeTable,
}

impl Reprojection {
    /// The reprojection of `key`, `nodes` table nodes; `None` when its CRS does
    /// not read or no part of the data has a lon/lat.
    pub fn build(key: ReprojectionKey, nodes: [usize; 2]) -> Option<Self> {
        let projection = Projection::from_proj4(&key.proj4)?;
        let e = key.edges;
        let bounds = GeoBounds::of_extent(&projection, [e.left, e.right], [e.bottom, e.top])?;
        let lut = SourceLut::build(&projection, bounds, nodes[0], nodes[1])?;
        let table = DisplayTable::new(&lut, e)?;
        let globe = GlobeTable::new(&projection, e);
        Some(Self {
            key,
            projection,
            bounds,
            table,
            globe,
        })
    }

    /// The lon/lat (degrees) under a point of the quad (its u/v, rows from the north).
    pub fn lon_lat(&self, (u, v): (f32, f32)) -> (f64, f64) {
        let GeoBounds { lon, lat } = self.bounds;
        let lon = lon[0] + f64::from(u) * (lon[1] - lon[0]);
        (lon, lat[1] - f64::from(v) * (lat[1] - lat[0]))
    }

    /// The data's u/v under a point of the quad, exactly (not through the table);
    /// `None` where the CRS has no x/y.
    pub fn data_uv(&self, quad: (f32, f32)) -> Option<(f32, f32)> {
        let (u, v) = self.data_uv_at(self.lon_lat(quad))?;
        Some((u as f32, v as f32))
    }

    /// The data's u/v at a lon/lat (degrees), exactly; `None` where the CRS has no x/y.
    pub fn data_uv_at(&self, (lon, lat): (f64, f64)) -> Option<(f64, f64)> {
        let (x, y) = self.projection.forward(lon, lat)?;
        Some(self.key.edges.uv(x, y))
    }

    /// The lon/lat (degrees) of a data u/v, exactly; `None` where it has none.
    pub fn lon_lat_at(&self, (u, v): (f64, f64)) -> Option<(f64, f64)> {
        let (x, y) = self.key.edges.xy(u, v);
        self.projection.inverse(x, y)
    }

    /// The data's u and v ranges under fractions `u` × `v` of the quad (from its
    /// top left), from `WINDOW_SAMPLES`² exact points, clamped to the data; `None`
    /// when none of them falls on it. Asked once per resting view (detail tiles).
    pub fn data_window(&self, u: (f64, f64), v: (f64, f64)) -> Option<[(f64, f64); 2]> {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let at = |(t0, t1): (f64, f64), k: usize| {
            t0 + (t1 - t0) * k as f64 / (WINDOW_SAMPLES - 1) as f64
        };
        for j in 0..WINDOW_SAMPLES {
            let vj = at(v, j) as f32;
            for i in 0..WINDOW_SAMPLES {
                let Some((du, dv)) = self.data_uv((at(u, i) as f32, vj)) else {
                    continue;
                };
                for (a, d) in [du, dv].into_iter().enumerate() {
                    lo[a] = lo[a].min(f64::from(d));
                    hi[a] = hi[a].max(f64::from(d));
                }
            }
        }
        let axis = |a: usize| {
            let (l, h) = (lo[a].max(0.0), hi[a].min(1.0));
            (l < h).then_some((l, h))
        };
        Some([axis(0)?, axis(1)?])
    }

    /// [`Self::data_window`] under longitudes `lon` and latitudes `lat` (degrees),
    /// which may run past the quad (longitudes wrap through the CRS).
    pub fn data_window_lon_lat(&self, lon: (f64, f64), lat: (f64, f64)) -> Option<[(f64, f64); 2]> {
        let GeoBounds { lon: lo, lat: la } = self.bounds;
        let u = |l: f64| (l - lo[0]) / (lo[1] - lo[0]);
        let v = |l: f64| (la[1] - l) / (la[1] - la[0]);
        self.data_window((u(lon.0), u(lon.1)), (v(lat.1), v(lat.0)))
    }

    /// The point of the quad over a data u/v; `None` where it has no lon/lat.
    pub fn quad_uv(&self, (u, v): (f32, f32)) -> Option<(f32, f32)> {
        let (lon, lat) = self.lon_lat_at((f64::from(u), f64::from(v)))?;
        let GeoBounds { lon: lo, lat: la } = self.bounds;
        let qu = (lon - lo[0]) / (lo[1] - lo[0]);
        let qv = (la[1] - lat) / (la[1] - la[0]);
        (qu.is_finite() && qv.is_finite()).then_some((qu as f32, qv as f32))
    }
}

/// A layer's reprojection: the one its heatmap draws through, and the one being built.
#[derive(Default)]
pub struct ReprojectionSlot {
    pub ready: Option<Arc<Reprojection>>,
    pending: Option<(ReprojectionKey, mpsc::Receiver<Option<Reprojection>>)>,
    /// A key whose build failed, not tried again.
    failed: Option<ReprojectionKey>,
    /// The last view table of `ready` and the part of the quad it spans
    /// (`view.rs`), kept for the heatmaps rebuilt under the same view.
    view: Option<([f32; 4], DisplayTable)>,
    /// Last visible quad fraction and egui timestamp, for `detail::SETTLE` debounce.
    view_seen: Option<([f32; 4], f64)>,
}
