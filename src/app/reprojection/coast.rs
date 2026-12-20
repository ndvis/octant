//! The 2D coastlines in the display a heatmap is drawn in: a GPU display
//! projects the lon/lat polylines in the vertex shader (`coastline.wgsl`); any
//! other display gets them projected here on the CPU, cut where it tears them
//! apart, cached per display and level of detail. Every display gets
//! coastlines.

use std::sync::Arc;

use crate::app::OctantApp;
use crate::data::crs::lut::GeoBounds;
use crate::plots::coastline::CoastlineDisplay;
use crate::plots::{CoastlineLod, PlotType, expand_coastline_line_list};

/// Share of the display's world width past which a projected segment is cut: a
/// segment that long jumped across a seam or an interruption. The world's, not
/// the data's box, so a line suits every dataset in that display.
pub(super) const MAX_JUMP: f64 = 0.5;

/// What the 2D coastline renderer holds, and the last projected line list.
#[derive(Default)]
pub struct DisplayCoastlines {
    /// The current level's lon/lat polylines when they came from a fetch (the
    /// browser does not keep finer levels to load them again).
    lon_lat: Option<Arc<[f32]>>,
    /// The display the renderer's vertices are in; `None` for lon/lat.
    shown: Option<Arc<str>>,
    /// Under Native, this frame's CRS, bounds and Goode centre.
    native: Option<super::coast_native::NativeCoast>,
    /// The last projected line lists (newest last) and what they were projected for.
    projected: Vec<(Arc<str>, CoastlineLod, Arc<[f32]>)>,
}

impl DisplayCoastlines {
    /// The renderer now holds the lon/lat polylines `verts` of a new level.
    pub fn arrived(&mut self, verts: &[f32]) {
        self.lon_lat = Some(verts.into());
        self.shown = None;
    }

    /// Whether the renderer's vertices are display x/y.
    pub fn projected(&self) -> bool {
        self.shown.is_some()
    }

    /// Under Native, this frame's coastline bounds (`NativeCoast::bounds`).
    pub(crate) fn native_bounds(&self) -> Option<[f64; 4]> {
        self.native.as_ref().map(|n| n.bounds)
    }
}

/// How far (share of its own length) a projected segment's midpoint may land
/// from halfway between its ends: farther, the segment crosses a tear (an
/// interruption, a seam), where the midpoint falls on one side of the gap.
/// `coastline.wgsl` `COAST_TEAR` holds the same share (a test compares them).
const TEAR: f64 = 0.25;
/// Halvings of a torn segment, so each side is drawn up to the tear (a 1°
/// segment ends within about 0.001° of it).
const BISECTIONS: u32 = 10;

/// The line list `[x0, y0, x1, y1, ...]` of lon/lat `line` (a line list in
/// degrees, split at the antimeridian) through `to_display`: segments with an
/// end it cannot project (the far side of an orthographic globe) are dropped,
/// those that cross a tear (`TEAR`) or are longer than `max_jump` (display
/// units, a jump across a seam) are bisected so each side ends at it.
pub fn project_line_list(
    line: &[f32],
    to_display: impl Fn(f64, f64) -> Option<(f64, f64)>,
    max_jump: f64,
) -> Vec<f32> {
    let mut out = Vec::with_capacity(line.len());
    let (segments, _) = line.as_chunks::<4>();
    for &[lon0, lat0, lon1, lat1] in segments {
        let a = (f64::from(lon0), f64::from(lat0));
        let b = (f64::from(lon1), f64::from(lat1));
        let (Some(pa), Some(pb)) = (to_display(a.0, a.1), to_display(b.0, b.1)) else {
            continue;
        };
        let piece = Piece { a, b, pa, pb };
        push_untorn(&mut out, &to_display, piece, BISECTIONS, max_jump);
    }
    out
}

/// Projected line lists kept: every level of detail of one display.
const CACHED_LINES: usize = 3;

/// The display's whole world's width (its x units); the data box's when the
/// world has no box.
pub(super) fn world_width(r: &super::Reprojection) -> f64 {
    let world = GeoBounds {
        lon: [-180.0, 180.0],
        lat: [-90.0, 90.0],
    };
    let b = r.mapping.display_box(world).unwrap_or(r.bounds);
    b.lon[1] - b.lon[0]
}

/// A segment in lon/lat and its projected ends.
#[derive(Clone, Copy)]
struct Piece {
    a: (f64, f64),
    b: (f64, f64),
    pa: (f64, f64),
    pb: (f64, f64),
}

/// Pushes `p` when its projection is continuous along it, else its halves
/// (down to `depth` halvings), leaving out the piece the tear runs through.
fn push_untorn(
    out: &mut Vec<f32>,
    to_display: &impl Fn(f64, f64) -> Option<(f64, f64)>,
    p: Piece,
    depth: u32,
    max_jump: f64,
) {
    let Piece { a, b, pa, pb } = p;
    let len = (pb.0 - pa.0).hypot(pb.1 - pa.1);
    let m = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let Some(pm) = to_display(m.0, m.1) else {
        return;
    };
    let off = (pm.0 - (pa.0 + pb.0) / 2.0).hypot(pm.1 - (pa.1 + pb.1) / 2.0);
    if off <= TEAR * len && len <= max_jump {
        out.extend([pa.0, pa.1, pb.0, pb.1].map(|v| v as f32));
    } else if depth > 0 {
        // Torn, or so long it jumped a seam: each half reaches the tear.
        let first = Piece {
            a,
            b: m,
            pa,
            pb: pm,
        };
        let second = Piece {
            a: m,
            b,
            pa: pm,
            pb,
        };
        push_untorn(out, to_display, first, depth - 1, max_jump);
        push_untorn(out, to_display, second, depth - 1, max_jump);
    }
}

impl OctantApp {
    /// What the 2D coastlines' vertices are placed in
    /// (`plots::CoastlineUniforms::display`).
    pub(crate) fn coastline_2d_display(&self) -> CoastlineDisplay {
        if self.geo.coastline_2d.projected() {
            return CoastlineDisplay::CPU;
        }
        if let Some(r) = self.base_reprojection() {
            return r
                .mapping
                .gpu()
                .map_or_else(CoastlineDisplay::default, CoastlineDisplay::gpu);
        }
        match self
            .geo
            .coastline_2d
            .native
            .as_ref()
            .and_then(|n| n.goode_lon_0)
        {
            Some(lon_0) => CoastlineDisplay {
                kind: crate::plots::display_projection::GOODE_KIND,
                centre: [lon_0 as f32, 0.0],
            },
            None => CoastlineDisplay::default(),
        }
    }

    /// Puts the 2D coastline renderer's vertices in the display the base
    /// heatmap is drawn in, when coastlines are shown over it.
    pub(crate) fn sync_display_coastlines(&mut self, plot_type: PlotType) {
        // Once a frame, before the coastlines' display and bounds are read.
        self.geo.coastline_2d.native = self.native_coast();
        if plot_type != PlotType::Heatmap || !self.draws_coastlines(plot_type) {
            return;
        }
        if self.geo.coastline_renderer.is_none() || self.wgpu_render_state.is_none() {
            return;
        }
        let wanted = self.coastline_cpu_space();
        if self.geo.coastline_2d.shown == wanted {
            return;
        }
        let lod = self.geo.coastline_current_lod;
        let lon_lat = self.geo.coastline_2d.lon_lat.clone();
        let source = || {
            (lon_lat.clone())
                .unwrap_or_else(|| crate::plots::load_coastline_sync(lod).as_slice().into())
        };
        let line = wanted.as_ref().map(|space| {
            let cached = (self.geo.coastline_2d.projected.iter())
                .find(|(s, l, _)| s == space && *l == lod)
                .map(|(_, _, line)| Arc::clone(line));
            cached.unwrap_or_else(|| {
                // shortcut: projected on the UI thread (the 10 m level takes a
                // noticeable moment); move it off the frame if that shows.
                let degrees = expand_coastline_line_list(&source());
                let line: Arc<[f32]> = self.project_coastlines(&degrees).unwrap_or_default().into();
                let projected = &mut self.geo.coastline_2d.projected;
                if projected.len() >= CACHED_LINES {
                    projected.remove(0);
                }
                projected.push((Arc::clone(space), lod, Arc::clone(&line)));
                line
            })
        });
        let (Some(renderer), Some(rs)) = (&self.geo.coastline_renderer, &self.wgpu_render_state)
        else {
            return;
        };
        match line {
            Some(line) => renderer.swap_line_list(&rs.device, &rs.queue, &line),
            None => renderer.swap_vertices(&rs.device, &rs.queue, &source()),
        }
        self.geo.coastline_2d.shown = wanted;
    }

    /// What the 2D coastlines are projected into on the CPU: a display composed
    /// on the CPU, or under Native the data's own CRS; `None` when the vertices
    /// stay lon/lat (lon/lat, or a GPU display projecting them).
    fn coastline_cpu_space(&self) -> Option<Arc<str>> {
        if let Some(r) = self.base_reprojection() {
            return r.key.display.clone().filter(|_| r.mapping.composed());
        }
        let native = self.geo.coastline_2d.native.as_ref()?;
        // Goode is projected by the shaders (`goode.wgsl`).
        native
            .goode_lon_0
            .is_none()
            .then(|| Arc::clone(&native.proj4))
    }

    /// Lon/lat line list `degrees` in that space, cut where it tears.
    fn project_coastlines(&self, degrees: &[f32]) -> Option<Vec<f32>> {
        if let Some(r) = self.base_reprojection() {
            let to_display = |lon, lat| r.mapping.display_xy(lon, lat);
            return Some(project_line_list(
                degrees,
                to_display,
                MAX_JUMP * world_width(r),
            ));
        }
        let proj4 = &self.geo.coastline_2d.native.as_ref()?.proj4;
        let source = crate::data::crs::projection::Projection::from_proj4(proj4)?;
        let to_data = |lon, lat| source.forward(lon, lat);
        // No length cut: the data's box is no world width (a regional tile would
        // lose every longer segment), and the midpoint check cuts the seams.
        Some(project_line_list(degrees, to_data, f64::INFINITY))
    }
}

#[cfg(test)]
#[path = "coast_tests.rs"]
mod tests;
