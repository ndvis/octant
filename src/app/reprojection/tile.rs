//! A detail tile drawn in lon/lat or another display: its own small table over
//! the part of the quad it covers (in lon/lat under a GPU display), so it lands
//! where the hover's exact mapping says even when zoomed far past the plot's
//! table nodes.

use std::sync::Arc;

use eframe::egui_wgpu::RenderState;

use super::{DataEdges, DisplayTable, Reprojection};
use crate::app::layers::Layer;
use crate::data::MatrixData;
use crate::data::crs::lut::{GeoBounds, SourceLut};
use crate::plots::{HeatmapRenderer, QuadDisplay};

/// Nodes per side of a tile's table (a few ms to build).
const TILE_NODES: usize = 128;
/// Points per side sampled for the part of the quad a tile covers.
const GRID_SAMPLES: usize = 17;
/// Points per side sampled for the lon/lat box under part of a GPU display.
const BOX_SAMPLES: usize = 17;

impl Reprojection {
    /// Where a tile of the data's `[u0, v0, u1, v1]` sits on the quad (the box
    /// around its lon/lat extent) and its table over that box; `None` where it
    /// has no lon/lat.
    pub fn tile_table(&self, data: [f32; 4]) -> Option<([f32; 4], DisplayTable)> {
        let [u0, v0, u1, v1] = data.map(f64::from);
        let ((left, top), (right, bottom)) = (self.key.edges.xy(u0, v0), self.key.edges.xy(u1, v1));
        let edges = DataEdges {
            left,
            right,
            top,
            bottom,
        };
        let quad = self.quad_window(data, edges)?;
        Some((quad, self.table_over(quad, edges)?))
    }

    /// A `TILE_NODES`² table over `quad` (`[u0, v0, u1, v1]` of the quad) of the
    /// cells within `edges`.
    pub(super) fn table_over(&self, quad: [f32; 4], edges: DataEdges) -> Option<DisplayTable> {
        let (west, north) = self.box_point((quad[0], quad[1]));
        let (east, south) = self.box_point((quad[2], quad[3]));
        let part = GeoBounds {
            lon: [west, east],
            lat: [south, north],
        };
        let geo = match self.mapping.gpu() {
            Some(_) => self.lon_lat_box(part)?,
            None => part,
        };
        table_in(&self.mapping, part, geo, [TILE_NODES; 2], edges)
    }

    /// The lon/lat box under `part` of a GPU display, from `BOX_SAMPLES`²
    /// points, padded by one sample step, clamped to the globe.
    pub(super) fn lon_lat_box(&self, part: GeoBounds) -> Option<GeoBounds> {
        let n = (BOX_SAMPLES - 1) as f64;
        let at = |r: [f64; 2], k: usize| r[0] + (r[1] - r[0]) * k as f64 / n;
        let mut lon = [f64::INFINITY, f64::NEG_INFINITY];
        let mut lat = lon;
        for j in 0..BOX_SAMPLES {
            for i in 0..BOX_SAMPLES {
                let p = self.mapping.to_lon_lat(at(part.lon, i), at(part.lat, j));
                let Some((lo, la)) = p else {
                    continue;
                };
                lon = [lon[0].min(lo), lon[1].max(lo)];
                lat = [lat[0].min(la), lat[1].max(la)];
            }
        }
        let pad = |r: [f64; 2], limit: f64| {
            let step = (r[1] - r[0]) / n;
            [(r[0] - step).max(-limit), (r[1] + step).min(limit)]
        };
        (lon[0] < lon[1] && lat[0] < lat[1]).then(|| GeoBounds {
            lon: pad(lon, 180.0),
            lat: pad(lat, 90.0),
        })
    }

    /// A detail tile's globe table, over the data's `[u0, v0, u1, v1]`.
    pub fn tile_globe(&self, uv: [f32; 4]) -> super::GlobeTable {
        super::GlobeTable::over(&self.mapping.source, self.key.edges, uv.map(f64::from))
    }

    /// The box on the quad around the data's `[u0, v0, u1, v1]`, from an interior
    /// sample grid plus any pole inside `edges`, padded and clamped to the quad.
    fn quad_window(&self, [u0, v0, u1, v1]: [f32; 4], edges: DataEdges) -> Option<[f32; 4]> {
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        let along = |a: f32, b: f32, k: usize| a + (b - a) * k as f32 / (GRID_SAMPLES - 1) as f32;
        for j in 0..GRID_SAMPLES {
            let v = along(v0, v1, j);
            for i in 0..GRID_SAMPLES {
                let Some((qu, qv)) = self.quad_uv((along(u0, u1, i), v)) else {
                    continue;
                };
                lo = [lo[0].min(qu), lo[1].min(qv)];
                hi = [hi[0].max(qu), hi[1].max(qv)];
            }
        }
        let (x_lo, x_hi) = (edges.left.min(edges.right), edges.left.max(edges.right));
        let (y_lo, y_hi) = (edges.bottom.min(edges.top), edges.bottom.max(edges.top));
        let la = self.bounds.lat;
        for pole in [-90.0, 90.0] {
            for pole_lon in [-160.0, -100.0, -60.0, 20.0, 30.0, 140.0] {
                if let Some((px, py)) = self.mapping.source.forward(pole_lon, pole)
                    && (x_lo..=x_hi).contains(&px)
                    && (y_lo..=y_hi).contains(&py)
                {
                    let qv = ((la[1] - pole) / (la[1] - la[0])) as f32;
                    if qv.is_finite() {
                        lo[1] = lo[1].min(qv);
                        hi[1] = hi[1].max(qv);
                    }
                    break;
                }
            }
        }
        if lo[0] > hi[0] || lo[1] > hi[1] {
            return None;
        }
        let step = [
            (hi[0] - lo[0]) / (GRID_SAMPLES - 1) as f32,
            (hi[1] - lo[1]) / (GRID_SAMPLES - 1) as f32,
        ];
        let l = [(lo[0] - step[0]).max(0.0), (lo[1] - step[1]).max(0.0)];
        let h = [(hi[0] + step[0]).min(1.0), (hi[1] + step[1]).min(1.0)];
        (l[0] < h[0] && l[1] < h[1]).then_some([l[0], l[1], h[0], h[1]])
    }
}

/// A table of `nodes` of the cells within `edges` for a quad spanning `part`
/// of the display: over `part` itself, composed with the display, or under a
/// GPU display over the lon/lat box `geo`, the shader taking the quad there.
pub(super) fn table_in(
    mapping: &super::Mapping,
    part: GeoBounds,
    geo: GeoBounds,
    nodes: [usize; 2],
    edges: DataEdges,
) -> Option<DisplayTable> {
    let lut = match mapping.gpu() {
        Some(_) => SourceLut::build_with(|o, a| mapping.source_xy(o, a), geo, nodes[0], nodes[1])?,
        None => SourceLut::build_with(
            |x, y| mapping.display_to_source(x, y),
            part,
            nodes[0],
            nodes[1],
        )?,
    };
    let mut table = DisplayTable::new(&lut, edges)?;
    table.display = quad_display(mapping, part, geo);
    Some(table)
}

/// How a quad spanning `part` of the display reads a table over `geo`: through
/// the GPU display's inverse, or (none) straight over the quad.
pub(super) fn quad_display(
    mapping: &super::Mapping,
    part: GeoBounds,
    geo: GeoBounds,
) -> QuadDisplay {
    let Some(gpu) = mapping.gpu() else {
        return QuadDisplay::default();
    };
    let corners = |b: GeoBounds| [b.lon[0], b.lat[1], b.lon[1], b.lat[0]].map(|v| v as f32);
    QuadDisplay {
        kind: gpu.kind(),
        display_box: corners(part),
        table_box: corners(geo),
        centre: gpu.centre(),
    }
}

/// `layer`'s detail heatmap for a tile of `matrix` at the data's `uv`: through
/// its own table when the layer is reprojected (rewritten in the renderer it
/// has when that fits), none when the tile has no lon/lat.
pub(crate) fn sync_detail_heatmap(
    layer: &mut Layer,
    rs: &RenderState,
    matrix: &MatrixData,
    uv: [f32; 4],
) {
    let tiled = match layer
        .data
        .reprojection
        .ready
        .as_deref()
        .map(|r| r.tile_table(uv))
    {
        Some(None) => {
            layer.renderers.detail = None;
            return;
        }
        t => t.flatten(),
    };
    let (values, w, h) = (&matrix.values, matrix.width, matrix.height);
    let reusable =
        layer.renderers.detail.as_ref().filter(|r| {
            r.capacity() >= w.saturating_mul(h) && r.is_reprojected() == tiled.is_some()
        });
    let updated = reusable.filter(|r| {
        tiled
            .as_ref()
            .is_none_or(|(_, t)| r.update_table(&rs.queue, &t.as_heatmap()))
    });
    let bounds = tiled.as_ref().map_or(uv, |(quad, _)| *quad);
    let (device, format) = (&rs.device, rs.target_format);
    let r = match updated {
        Some(r) => {
            r.update_data_and_dimensions(&rs.queue, values, w, h, bounds);
            r.clone()
        }
        None => {
            let r = match &tiled {
                Some((_, t)) => HeatmapRenderer::new_reprojected(
                    device,
                    format,
                    values,
                    [w, h],
                    &t.as_heatmap(),
                ),
                None => HeatmapRenderer::new(device, format, values, w, h),
            };
            r.set_tile_bounds(bounds);
            Arc::new(r)
        }
    };
    layer.renderers.detail = Some(r);
}
