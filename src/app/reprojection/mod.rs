//! The base layer's heatmap drawn in lon/lat, where the coastlines are, when its
//! data is in a projected CRS (`plans/REPROJECTION_PLAN.md`, phase 3), or in a
//! preset display projection (`plans/PROJECTION_CHOICE_PLAN.md`, `mapping.rs`):
//! the quad spans the data's box in the display and each fragment reads its
//! cell through a table (`table.rs`, `quad.wgsl` `table_uv`), so values are
//! never resampled.
//!
//! A multiscale plot's detail tiles (`app::detail`) each draw through a small
//! table of their own over the part of the quad they cover (`tile.rs`), their
//! window on the plotted level's u/v found from the view (`data_window`).
//!
//! shortcut: base layer only (overlays and their tiles keep drawing on the base's
//! quad), no `MatrixPyramid` (one huge level); overlays are phase 9.

mod coast;
mod custom;
#[cfg(test)]
mod custom_tests;
mod display;
#[cfg(test)]
mod display_tests;
mod globe;
mod graticule;
mod graticule_labels;
mod mapping;
mod ortho;
mod point_cloud;
mod poll;
mod renderers;
mod surface;
#[cfg(test)]
mod surface_tests;
mod table;
#[cfg(test)]
mod table_tests;
mod tile;
mod view;
#[cfg(test)]
mod view_tests;
mod volume;

use std::sync::{Arc, mpsc};

use crate::data::crs::lut::GeoBounds;

pub use coast::DisplayCoastlines;
pub use custom::ProjectionInput;
pub use display::{CustomDisplay, DisplayProjection};
pub use globe::GlobeTable;
pub use graticule::Graticule;
pub use mapping::Mapping;
pub use ortho::OrthoCentre;
pub(crate) use poll::follows_choice;
pub(crate) use renderers::{coastline_for, heatmap_for, sphere_for, surface_for};
pub use table::{DataEdges, DisplayTable};
pub(crate) use tile::sync_detail_heatmap;
pub(crate) use volume::box_aspect;

/// Nodes of the table.
#[cfg(not(target_arch = "wasm32"))]
const NODES: [usize; 2] = crate::data::crs::lut::SourceLut::NODES;
/// shortcut: the browser builds the table on the UI thread (`spawn_background`
/// runs inline there), so a quarter of the nodes (about 60 ms); build it in the
/// data worker, at full size, with the zoomed-in tables of phase 5.
#[cfg(target_arch = "wasm32")]
const NODES: [usize; 2] = [512, 256];

/// Points per side sampled for the data window under a view (`data_window`).
const WINDOW_SAMPLES: usize = 17;

/// What a reprojection is built from: the CRS, the plotted data's edges, and
/// the display's proj string (`None` for lon/lat).
#[derive(Debug, Clone, PartialEq)]
pub struct ReprojectionKey {
    pub proj4: Arc<str>,
    pub edges: DataEdges,
    pub display: Option<Arc<str>>,
    /// Whether the data's CRS is lon/lat (only drawn under a display).
    pub geographic: bool,
}

/// A heatmap's way into lon/lat or another display.
pub struct Reprojection {
    pub key: ReprojectionKey,
    pub mapping: Mapping,
    /// The box the quad spans in the display's x/y (`lon` holding x, `lat`
    /// y): lon/lat degrees under a lon/lat display.
    pub bounds: GeoBounds,
    /// The data's lon/lat box (the table's under a GPU display).
    pub geo: GeoBounds,
    pub table: DisplayTable,
    /// The sphere's table, from the data's u/v to lon/lat.
    pub globe: GlobeTable,
    /// The surface's table in the display's x/y, when only the CPU projects
    /// the display (`surface.rs`).
    pub plane: Option<GlobeTable>,
}

impl Reprojection {
    /// The reprojection of `key`, `nodes` table nodes; `None` when its CRS does
    /// not read or no part of the data has a lon/lat.
    pub fn build(key: ReprojectionKey, nodes: [usize; 2]) -> Option<Self> {
        let mapping = Mapping::new(&key)?;
        let e = key.edges;
        let (x, y) = ([e.left, e.right], [e.bottom, e.top]);
        let geo = GeoBounds::of_extent(&mapping.source, x, y)?;
        let bounds = mapping.display_box(geo)?;
        let table = tile::table_in(&mapping, bounds, geo, nodes, e)?;
        let globe = GlobeTable::new(&mapping.source, e);
        let plane = (mapping.composed()).then(|| surface::plane_table(&mapping, &globe));
        Some(Self {
            key,
            mapping,
            bounds,
            geo,
            table,
            globe,
            plane,
        })
    }

    /// This reprojection in `key`'s display, its lon/lat table kept: `None`
    /// unless `key` differs only in the display and neither display is
    /// composed into the table on the CPU. Switching display then builds nothing.
    pub fn with_display(&self, key: &ReprojectionKey) -> Option<Self> {
        let ReprojectionKey {
            proj4,
            edges,
            display: _,
            geographic,
        } = key;
        let k = &self.key;
        let same = *proj4 == k.proj4 && *edges == k.edges && *geographic == k.geographic;
        let mapping = Mapping::new(key)?;
        if !same || self.mapping.composed() || mapping.composed() {
            return None;
        }
        let bounds = mapping.display_box(self.geo)?;
        let display = tile::quad_display(&mapping, bounds, self.geo);
        Some(Self {
            key: key.clone(),
            mapping,
            bounds,
            geo: self.geo,
            table: DisplayTable {
                display,
                ..self.table.clone()
            },
            globe: self.globe.clone(),
            plane: None,
        })
    }

    /// The centre (radians) `next` turns this reprojection's display to, when
    /// that is all that differs for its heatmaps: same table, box and display.
    pub fn turned_to(&self, next: &Self) -> Option<[f32; 2]> {
        let (a, b) = (self.mapping.gpu()?, next.mapping.gpu()?);
        let same = a.kind() == b.kind() && self.bounds == next.bounds;
        (same && Arc::ptr_eq(&self.table.u, &next.table.u)).then(|| b.centre())
    }

    /// The display x/y under a point of the quad (its u/v, rows from the north).
    pub fn box_point(&self, (u, v): (f32, f32)) -> (f64, f64) {
        let GeoBounds { lon: x, lat: y } = self.bounds;
        let bx = x[0] + f64::from(u) * (x[1] - x[0]);
        (bx, y[1] - f64::from(v) * (y[1] - y[0]))
    }

    /// The lon/lat (degrees) under a point of the quad; `None` off the display's world.
    pub fn lon_lat(&self, quad: (f32, f32)) -> Option<(f64, f64)> {
        let (x, y) = self.box_point(quad);
        self.mapping.to_lon_lat(x, y)
    }

    /// The data's u/v under a point of the quad, exactly (not through the table);
    /// `None` where the CRS has no x/y.
    pub fn data_uv(&self, quad: (f32, f32)) -> Option<(f32, f32)> {
        let (u, v) = self.data_uv_at(self.lon_lat(quad)?)?;
        Some((u as f32, v as f32))
    }

    /// The data's u/v at a lon/lat (degrees), exactly; `None` where the CRS has no x/y.
    pub fn data_uv_at(&self, (lon, lat): (f64, f64)) -> Option<(f64, f64)> {
        let (x, y) = self.mapping.source_xy(lon, lat)?;
        Some(self.key.edges.uv(x, y))
    }

    /// The lon/lat (degrees) of a data u/v, exactly; `None` where it has none.
    pub fn lon_lat_at(&self, (u, v): (f64, f64)) -> Option<(f64, f64)> {
        let (x, y) = self.key.edges.xy(u, v);
        self.mapping.source.inverse(x, y)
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
    /// which may run past the quad (longitudes wrap through the CRS). The
    /// sphere's, whose reprojection is always lon/lat.
    pub fn data_window_lon_lat(&self, lon: (f64, f64), lat: (f64, f64)) -> Option<[(f64, f64); 2]> {
        let GeoBounds { lon: lo, lat: la } = self.bounds;
        let u = |l: f64| (l - lo[0]) / (lo[1] - lo[0]);
        let v = |l: f64| (la[1] - l) / (la[1] - la[0]);
        self.data_window((u(lon.0), u(lon.1)), (v(lat.1), v(lat.0)))
    }

    /// The point of the quad over a data u/v; `None` where it has no lon/lat.
    pub fn quad_uv(&self, (u, v): (f32, f32)) -> Option<(f32, f32)> {
        self.quad_of(self.lon_lat_at((f64::from(u), f64::from(v)))?)
    }

    /// The point of the quad at a lon/lat (degrees); `None` off the display.
    pub fn quad_of(&self, (lon, lat): (f64, f64)) -> Option<(f32, f32)> {
        let (x, y) = self.mapping.from_lon_lat(lon, lat)?;
        let GeoBounds { lon: bx, lat: by } = self.bounds;
        let qu = (x - bx[0]) / (bx[1] - bx[0]);
        let qv = (by[1] - y) / (by[1] - by[0]);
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
