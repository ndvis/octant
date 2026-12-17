//! The heatmap's table (`plots::HeatmapTable`) from a `SourceLut`: each node's
//! source x/y turned into the plotted data's u/v, so the shader reads cells
//! without knowing the CRS or the data's extent.

use std::sync::Arc;

use crate::data::crs::lut::SourceLut;
use crate::plots::QuadDisplay;

/// Where the plotted data's outer cell edges lie in its CRS (its unit), as the
/// heatmap draws it: west and east, north and south (rows run north to south,
/// columns west to east once oriented, `axis_flips`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DataEdges {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

impl DataEdges {
    /// The data's u/v of a CRS x/y (outside `[0, 1]` off the data).
    pub fn uv(&self, x: f64, y: f64) -> (f64, f64) {
        let Self {
            left,
            right,
            top,
            bottom,
        } = *self;
        ((x - left) / (right - left), (top - y) / (top - bottom))
    }

    /// The CRS x/y of a data u/v.
    pub fn xy(&self, u: f64, v: f64) -> (f64, f64) {
        let Self {
            left,
            right,
            top,
            bottom,
        } = *self;
        (left + u * (right - left), top - v * (top - bottom))
    }
}

/// A node outside the CRS's domain: off the data, so never drawn.
const OFF_DOMAIN: f32 = -2.0;

/// The heatmap's table: `nx` × `ny` nodes, each node's data u (`u`) and v
/// (`v`), then in `v` one flag per cell (1.0 where it is not blended); shared,
/// so the same lon/lat table serves every GPU display (`display`).
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayTable {
    pub nx: u32,
    pub ny: u32,
    pub u: Arc<[f32]>,
    pub v: Arc<[f32]>,
    /// How the quad reads it (over the quad itself by default).
    pub display: QuadDisplay,
}

impl DisplayTable {
    /// `lut`'s nodes as `edges`' data u/v; `None` when it has more nodes than
    /// the GPU's 32-bit sizes hold.
    pub fn new(lut: &SourceLut, edges: DataEdges) -> Option<Self> {
        let nx = u32::try_from(lut.nx).ok()?;
        let ny = u32::try_from(lut.ny).ok()?;
        let mut u = Vec::with_capacity(lut.xy.len());
        let mut v = Vec::with_capacity(lut.xy.len() + lut.nearest.len());
        for &[x, y] in lut.xy.iter() {
            let (du, dv) = edges.uv(x, y);
            let (fu, fv) = match du.is_finite() && dv.is_finite() {
                true => (du as f32, dv as f32),
                false => (OFF_DOMAIN, OFF_DOMAIN),
            };
            u.push(fu);
            v.push(fv);
        }
        v.extend(lut.nearest.iter().map(|&f| f32::from(f)));
        let (u, v) = (u.into(), v.into());
        let display = QuadDisplay::default();
        Some(Self {
            nx,
            ny,
            u,
            v,
            display,
        })
    }

    /// The table as the renderer takes it.
    pub fn as_heatmap(&self) -> crate::plots::HeatmapTable<'_> {
        crate::plots::HeatmapTable {
            nx: self.nx,
            ny: self.ny,
            u: &self.u,
            v: &self.v,
            display: self.display,
        }
    }
}
