//! The 2D coastlines in the display a heatmap is drawn in
//! (`plans/PROJECTION_CHOICE_PLAN.md` phases 3 and 3b): a GPU display projects
//! the lon/lat polylines in the vertex shader (`coastline.wgsl`); any other
//! display gets them projected here on the CPU, cut where it tears them apart,
//! cached per display and level of detail. Every display gets coastlines.

use std::sync::Arc;

use crate::app::OctantApp;
use crate::plots::coastline::CoastlineDisplay;
use crate::plots::{CoastlineLod, PlotType, expand_coastline_line_list};

/// Share of the display box's width past which a projected segment is cut: a
/// segment that long jumped across a seam or an interruption.
const MAX_JUMP: f64 = 0.5;

/// What the 2D coastline renderer holds, and the last projected line list.
#[derive(Default)]
pub struct DisplayCoastlines {
    /// The current level's lon/lat polylines when they came from a fetch (the
    /// browser does not keep finer levels to load them again).
    pub lon_lat: Option<Arc<[f32]>>,
    /// The display the renderer's vertices are in; `None` for lon/lat.
    shown: Option<Arc<str>>,
    /// The last projected line list and what it was projected for.
    projected: Option<(Arc<str>, CoastlineLod, Arc<[f32]>)>,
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
}

/// How far (share of its own length) a projected segment's midpoint may land
/// from halfway between its ends: farther, the segment crosses a tear (an
/// interruption, a seam), where the midpoint falls on one side of the gap.
const TEAR: f64 = 0.25;
/// Halvings of a torn segment, so each side is drawn up to the tear (a 1°
/// segment ends within about 0.001° of it).
const BISECTIONS: u32 = 10;

/// The line list `[x0, y0, x1, y1, ...]` of lon/lat `line` (a line list in
/// degrees, split at the antimeridian) through `to_display`: segments with an
/// end it cannot project (the far side of an orthographic globe) are dropped,
/// those that cross a tear (`TEAR`) are bisected so each side ends at it, and
/// any longer than `max_jump` (display units) is cut.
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
    if len > max_jump {
        return;
    }
    let m = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let Some(pm) = to_display(m.0, m.1) else {
        return;
    };
    let off = (pm.0 - (pa.0 + pb.0) / 2.0).hypot(pm.1 - (pa.1 + pb.1) / 2.0);
    if off <= TEAR * len {
        out.extend([pa.0, pa.1, pb.0, pb.1].map(|v| v as f32));
    } else if depth > 0 {
        let first = Piece { b: m, pb: pm, ..p };
        let second = Piece { a: m, pa: pm, ..p };
        push_untorn(out, to_display, first, depth - 1, max_jump);
        push_untorn(out, to_display, second, depth - 1, max_jump);
    }
}

impl OctantApp {
    /// What the 2D coastlines' vertices are placed in
    /// (`plots::CoastlineUniforms::display`).
    pub(crate) fn coastline_2d_display(&self) -> CoastlineDisplay {
        if self.coastline_2d.projected() {
            return CoastlineDisplay::CPU;
        }
        if let Some(r) = self.base_reprojection() {
            return r
                .mapping
                .gpu()
                .map_or_else(CoastlineDisplay::default, CoastlineDisplay::gpu);
        }
        match self.native_goode() {
            Some(igh) => CoastlineDisplay {
                kind: crate::plots::display_projection::GOODE_KIND,
                centre: [igh.frame().1 as f32, 0.0],
            },
            None => CoastlineDisplay::default(),
        }
    }

    /// Puts the 2D coastline renderer's vertices in the display the base
    /// heatmap is drawn in, when coastlines are shown over it.
    pub(crate) fn sync_display_coastlines(&mut self, plot_type: PlotType) {
        if plot_type != PlotType::Heatmap || !self.draws_coastlines(plot_type) {
            return;
        }
        if self.coastline_renderer.is_none() || self.wgpu_render_state.is_none() {
            return;
        }
        let wanted = self.coastline_cpu_space();
        if self.coastline_2d.shown == wanted {
            return;
        }
        let lod = self.coastline_current_lod;
        let lon_lat = self.coastline_2d.lon_lat.clone();
        let source = || {
            (lon_lat.clone())
                .unwrap_or_else(|| crate::plots::load_coastline_sync(lod).as_slice().into())
        };
        let line = wanted.as_ref().map(|space| {
            let cached = (self.coastline_2d.projected.as_ref())
                .filter(|(s, l, _)| s == space && *l == lod)
                .map(|(_, _, line)| Arc::clone(line));
            cached.unwrap_or_else(|| {
                // shortcut: projected on the UI thread (the 10 m level takes a
                // noticeable moment); move it off the frame if that shows.
                let degrees = expand_coastline_line_list(&source());
                let line: Arc<[f32]> = self.project_coastlines(&degrees).unwrap_or_default().into();
                self.coastline_2d.projected = Some((Arc::clone(space), lod, Arc::clone(&line)));
                line
            })
        });
        let (Some(renderer), Some(rs)) = (&self.coastline_renderer, &self.wgpu_render_state) else {
            return;
        };
        match line {
            Some(line) => renderer.swap_line_list(&rs.device, &rs.queue, &line),
            None => renderer.swap_vertices(&rs.device, &rs.queue, &source()),
        }
        self.coastline_2d.shown = wanted;
    }

    /// What the 2D coastlines are projected into on the CPU: a display composed
    /// on the CPU, or under Native the data's own CRS; `None` when the vertices
    /// stay lon/lat (lon/lat, or a GPU display projecting them).
    fn coastline_cpu_space(&self) -> Option<Arc<str>> {
        if let Some(r) = self.base_reprojection() {
            return r.key.display.clone().filter(|_| r.mapping.composed());
        }
        // Goode is projected by the shaders (`display.wgsl`).
        if self.native_goode().is_some() {
            return None;
        }
        self.native_coastline_edges()?;
        let crs = self.projected_crs(PlotType::Heatmap)?;
        Some(Arc::clone(&crs.proj4))
    }

    /// Under Native, the data's Goode grid when it is in one: then the 2D
    /// coastlines are projected in the vertex shader.
    fn native_goode(&self) -> Option<crate::data::crs::igh::Igh> {
        self.native_coastline_edges()?;
        let crs = self.projected_crs(PlotType::Heatmap)?;
        crate::data::crs::igh::Igh::from_proj4(&crs.proj4)
    }

    /// Under Native, where the 2D coastlines are placed, `[left, right, bottom,
    /// top]`: the plotted cell edges in the CRS's units, or for Goode (projected
    /// on the unit sphere by the shaders) in its sphere's radii from its origin.
    pub(crate) fn native_coastline_bounds(&self) -> Option<[f64; 4]> {
        let [left, right, bottom, top] = self.native_coastline_edges()?;
        let Some(igh) = self.native_goode() else {
            return Some([left, right, bottom, top]);
        };
        let (radius, _, (x0, y0)) = igh.frame();
        let x = |v: f64| (v - x0) / radius;
        let y = |v: f64| (v - y0) / radius;
        Some([x(left), x(right), y(bottom), y(top)])
    }

    /// Lon/lat line list `degrees` in that space, cut where it tears.
    fn project_coastlines(&self, degrees: &[f32]) -> Option<Vec<f32>> {
        if let Some(r) = self.base_reprojection() {
            let width = r.bounds.lon[1] - r.bounds.lon[0];
            let to_display = |lon, lat| r.mapping.from_lon_lat(lon, lat);
            return Some(project_line_list(degrees, to_display, MAX_JUMP * width));
        }
        let [left, right, _, _] = self.native_coastline_edges()?;
        let crs = self.projected_crs(PlotType::Heatmap)?;
        let source = crate::data::crs::projection::Projection::from_proj4(&crs.proj4)?;
        let to_data = |lon, lat| source.forward(lon, lat);
        Some(project_line_list(
            degrees,
            to_data,
            MAX_JUMP * (right - left),
        ))
    }

    /// Under Native, a heatmap of projected data on a regular grid: its plotted
    /// cell edges in the CRS's units, `[left, right, bottom, top]`, where the 2D
    /// coastlines, projected into that CRS, are placed.
    pub(crate) fn native_coastline_edges(&self) -> Option<[f64; 4]> {
        if self.display_projection != super::DisplayProjection::Native {
            return None;
        }
        self.projected_crs(PlotType::Heatmap)?;
        let grid = &self.layers.base.data.matrix.as_ref()?.grid;
        if grid.render_coord_mode() > 1 {
            return None;
        }
        let (x0, x1) = self.plotted_cell_edges(self.get_spatial_dim_index(0))?;
        let (y0, y1) = self.plotted_cell_edges(self.get_spatial_dim_index(1))?;
        Some([x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1)])
    }
}

#[cfg(test)]
#[path = "coast_tests.rs"]
mod tests;
