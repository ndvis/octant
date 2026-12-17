//! The surface under the slicer: where fractions of its cells lie on it
//! (`ui::slice_gizmo` places its box through this), its drawn heights, which
//! cells the box keeps, and where its u/v lie in the world (through the
//! display when reprojected).

use super::raycast_surface::SurfaceField;
use super::smooth::value_at;

use crate::app::reprojection::Reprojection;

/// Half the world width of a surface in `r`'s display: its box's aspect
/// (`surface_display.wgsl` `display_aspect`).
pub(super) fn box_aspect(r: &Reprojection) -> f32 {
    let b = r.bounds;
    (((b.lon[1] - b.lon[0]) / (b.lat[1] - b.lat[0])).abs() as f32).max(0.1)
}

impl SurfaceField<'_> {
    /// World x/z of surface point `(u, v)`: through the display when
    /// reprojected (off it, where it would be unprojected).
    pub fn uv_to_world(&self, u: f32, v: f32) -> (f32, f32) {
        let q = self.reprojection.and_then(|r| r.quad_uv((u, v)));
        let (qu, qv) = q.unwrap_or((u, v));
        ((2.0 * qu - 1.0) * self.aspect, 2.0 * qv - 1.0)
    }

    /// The surface point under world x/z; out of `[0, 1]` off the display.
    pub(super) fn world_to_uv(&self, x: f32, z: f32) -> (f32, f32) {
        let q = ((x / self.aspect + 1.0) * 0.5, (z + 1.0) * 0.5);
        match self.reprojection {
            Some(r) => r.data_uv(q).unwrap_or((-1.0, -1.0)),
            None => q,
        }
    }

    /// World x/z corners of the box the surface spans over `us` × `vs`.
    pub(super) fn world_box(&self, us: [f32; 2], vs: [f32; 2]) -> ((f32, f32), (f32, f32)) {
        if self.reprojection.is_some() {
            return ((-self.aspect, -1.0), (self.aspect, 1.0));
        }
        (
            self.uv_to_world(us[0], vs[0]),
            self.uv_to_world(us[1], vs[1]),
        )
    }

    /// Surface coordinate along x or y of `f`, a fraction of the grid's
    /// cells (cell `k` of `n` spans `[k/n, (k+1)/n)`): within cell `k`
    /// between its edges, midway between neighbouring centers (the outer
    /// ones `sample`'s), so irregular grids place it where their cells are.
    pub fn uv_of_fraction(&self, f: f32, along_x: bool) -> f32 {
        let n = if along_x {
            self.matrix.width
        } else {
            self.matrix.height
        };
        if n < 2 || self.matrix.grid.is_healpix() {
            return f;
        }
        let x = f.clamp(0.0, 1.0) * n as f32;
        let k = (x as usize).min(n - 1);
        let c = |j| self.center(j, along_x);
        let left = if k == 0 {
            self.sample(0, along_x)
        } else {
            0.5 * (c(k - 1) + c(k))
        };
        let right = if k + 1 == n {
            self.sample(n - 1, along_x)
        } else {
            0.5 * (c(k) + c(k + 1))
        };
        left + (right - left) * (x - k as f32)
    }

    /// World heights the drawn surface spans, the zero plane included.
    pub fn height_span(&self) -> (f32, f32) {
        let (low, high) = self.scale.bounds();
        let k = crate::utils::height::height_factor(false, self.mode) * self.disp;
        (k * low.min(0.0), k * high.max(0.0))
    }

    /// Whether the slicer keeps cell `(px, py)`: by its center, and by its
    /// value's height, as blocks are cut (smooth and step surfaces, cut
    /// between their vertices, closely).
    pub(super) fn kept(&self, cell: (usize, usize)) -> bool {
        let grid = (self.matrix.width, self.matrix.height);
        let h = self
            .scale
            .normalized(value_at(self.layer, self.matrix, cell.0, cell.1));
        self.slice.keeps_cell(cell, grid) && self.slice.keeps_height(h, &self.scale, self.relief)
    }
}
