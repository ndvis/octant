//! The base layer's heatmap drawn in lon/lat, where the coastlines are, when its
//! data is in a projected CRS (`plans/REPROJECTION_PLAN.md`, phase 3): the quad
//! spans the data's lon/lat box and each fragment reads its cell through a table
//! (`table.rs`, `quad.wgsl` `table_uv`), so values are never resampled.
//!
//! shortcut: one level, no pyramid or detail tiles, base layer only (overlays
//! keep drawing on the base's quad); multiscale and overlays are phases 4 and 9.

mod poll;
mod table;
#[cfg(test)]
mod table_tests;

use std::sync::{Arc, mpsc};

use crate::data::crs::lut::{GeoBounds, SourceLut};
use crate::data::crs::projection::Projection;

pub(crate) use poll::heatmap_for;
pub use table::{DataEdges, DisplayTable};

/// Nodes of the table.
#[cfg(not(target_arch = "wasm32"))]
const NODES: [usize; 2] = SourceLut::NODES;
/// shortcut: the browser builds the table on the UI thread (`spawn_background`
/// runs inline there), so a quarter of the nodes (about 60 ms); build it in the
/// data worker, at full size, with the zoomed-in tables of phase 5.
#[cfg(target_arch = "wasm32")]
const NODES: [usize; 2] = [512, 256];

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
        Some(Self {
            key,
            projection,
            bounds,
            table,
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
        let (lon, lat) = self.lon_lat(quad);
        let (x, y) = self.projection.forward(lon, lat)?;
        let (u, v) = self.key.edges.uv(x, y);
        Some((u as f32, v as f32))
    }

    /// The point of the quad over a data u/v; `None` where it has no lon/lat.
    pub fn quad_uv(&self, (u, v): (f32, f32)) -> Option<(f32, f32)> {
        let (x, y) = self.key.edges.xy(f64::from(u), f64::from(v));
        let (lon, lat) = self.projection.inverse(x, y)?;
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
}
