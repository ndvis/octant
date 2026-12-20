//! The base layer's heatmap drawn in lon/lat, where the coastlines are, when its
//! data is in a projected CRS, or in a preset display projection (`mapping.rs`):
//! the quad spans the data's box in the display and each fragment reads its
//! cell through a table (`table.rs`, `quad.wgsl` `table_uv`), so values are
//! never resampled.
//!
//! A multiscale plot's detail tiles (`app::detail`) each draw through a small
//! table of their own over the part of the quad they cover (`tile.rs`), their
//! window on the plotted level's u/v found from the view (`data_window`).
//!
//! Overlays on the base's grid share its reprojection (`renderers.rs`
//! `sync_overlay_reprojections`).
//!
//! shortcut: overlays on another lon/lat grid (`Alignment::Geo`) are not
//! drawn, and no `MatrixPyramid` (one huge level): an overlay with one stays
//! in the data's CRS over a reprojected base.

mod coast;
mod coast_native;
mod custom;
#[cfg(test)]
mod custom_tests;
mod display;
#[cfg(test)]
mod display_switch_tests;
#[cfg(test)]
mod display_tests;
mod globe;
mod graticule;
mod graticule_labels;
mod graticule_window;
mod mapping;
mod ortho;
#[cfg(test)]
mod ortho_tests;
#[cfg(test)]
mod overlay_tests;
mod poll;
mod renderers;
mod table;
#[cfg(test)]
mod table_tests;
mod tile;
mod view;
#[cfg(test)]
mod view_tests;

use std::sync::{Arc, mpsc};

use crate::data::crs::lut::GeoBounds;

pub use coast::DisplayCoastlines;
pub use custom::{ProjectionInput, Refusal};
#[cfg(test)]
pub use display::CustomDisplay;
pub use display::DisplayProjection;
pub use globe::GlobeTable;
pub use graticule::Graticule;
pub use mapping::Mapping;
pub use ortho::OrthoCentre;
pub(crate) use ortho::centre_of as orthographic_centre;
pub(crate) use renderers::{
    coastline_for, drawn_reprojection, heatmap_for, release_draped_heights, reprojectable,
    sphere_for,
};
pub use table::{DataEdges, DisplayTable};
pub(crate) use tile::sync_detail_heatmap;

/// Nodes of the table.
#[cfg(not(target_arch = "wasm32"))]
const NODES: [usize; 2] = crate::data::crs::lut::SourceLut::NODES;
/// shortcut: the browser builds the table on the UI thread (`spawn_background`
/// runs inline there), so a quarter of the nodes (about 60 ms); build it in the
/// data worker, at full size (the zoomed-in tables of `view.rs` are also
/// built on the frame).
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

impl ReprojectionKey {
    /// Whether this is the sphere's key (projected data in lon/lat), the one
    /// that builds a `GlobeTable`.
    pub fn wants_globe(&self) -> bool {
        self.display.is_none() && !self.geographic
    }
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
    /// The sphere's table, from the data's u/v to lon/lat; only for projected
    /// data in lon/lat, the one key the sphere asks for (`wanted_reprojection`).
    pub globe: Option<GlobeTable>,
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
        let globe = key
            .wants_globe()
            .then(|| GlobeTable::new(&mapping.source, e));
        Some(Self {
            key,
            mapping,
            bounds,
            geo,
            table,
            globe,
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
        // A key that wants the sphere's table this one lacks builds it off the frame.
        let globe_missing = key.wants_globe() && self.globe.is_none();
        if !same || globe_missing || self.mapping.composed() {
            return None;
        }
        let mapping = self.mapping.with_display(key.display.as_deref())?;
        if mapping.composed() {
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
            globe: self.globe.clone().filter(|_| key.wants_globe()),
        })
    }

    /// The display x/y under a point of the quad (its u/v, rows from the north).
    pub fn box_point(&self, (u, v): (f32, f32)) -> (f64, f64) {
        self.box_xy(f64::from(u), f64::from(v))
    }

    /// [`Self::box_point`] in `f64`.
    fn box_xy(&self, u: f64, v: f64) -> (f64, f64) {
        let GeoBounds { lon: x, lat: y } = self.bounds;
        (x[0] + u * (x[1] - x[0]), y[1] - v * (y[1] - y[0]))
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
    /// top left), clamped to the data; `None` when none of them falls on it.
    /// Asked once per resting view (detail tiles).
    pub fn data_window(&self, u: (f64, f64), v: (f64, f64)) -> Option<[(f64, f64); 2]> {
        self.window_through(u, v, |qu, qv| {
            let (x, y) = self.box_xy(qu, qv);
            self.mapping.to_lon_lat(x, y)
        })
    }

    /// [`Self::data_window`] under longitudes `lon` and latitudes `lat` (degrees),
    /// which may run past the quad (longitudes wrap through the CRS): the sphere's.
    pub fn data_window_lon_lat(&self, lon: (f64, f64), lat: (f64, f64)) -> Option<[(f64, f64); 2]> {
        self.window_through(lon, lat, |lon, lat| Some((lon, lat)))
    }

    /// The data's u/v ranges, clamped to the data, of `WINDOW_SAMPLES`² exact
    /// points over `a` × `b`, each placed in lon/lat by `lon_lat`.
    fn window_through(
        &self,
        a: (f64, f64),
        b: (f64, f64),
        lon_lat: impl Fn(f64, f64) -> Option<(f64, f64)>,
    ) -> Option<[(f64, f64); 2]> {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let at = |(t0, t1): (f64, f64), k: usize| {
            t0 + (t1 - t0) * k as f64 / (WINDOW_SAMPLES - 1) as f64
        };
        for j in 0..WINDOW_SAMPLES {
            let bj = at(b, j);
            for i in 0..WINDOW_SAMPLES {
                let Some((du, dv)) = lon_lat(at(a, i), bj).and_then(|p| self.data_uv_at(p)) else {
                    continue;
                };
                for (k, d) in [du, dv].into_iter().enumerate() {
                    lo[k] = lo[k].min(d);
                    hi[k] = hi[k].max(d);
                }
            }
        }
        let axis = |k: usize| {
            let (l, h) = (lo[k].max(0.0), hi[k].min(1.0));
            (l < h).then_some((l, h))
        };
        Some([axis(0)?, axis(1)?])
    }

    /// The point of the quad over a data u/v; `None` where it has no lon/lat.
    pub fn quad_uv(&self, (u, v): (f32, f32)) -> Option<(f32, f32)> {
        self.quad_of(self.lon_lat_at((f64::from(u), f64::from(v)))?)
    }

    /// The point of the quad at a lon/lat (degrees); `None` off the display.
    pub fn quad_of(&self, (lon, lat): (f64, f64)) -> Option<(f32, f32)> {
        let (x, y) = self.mapping.display_xy(lon, lat)?;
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
