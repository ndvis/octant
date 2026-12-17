//! A heatmap drawn in lon/lat (`app/reprojection`): the quad spans a lon/lat box
//! and reads the data through a table in its coordinate buffers (coord mode 6).

use std::sync::atomic::Ordering;

use super::heatmap::HeatmapRenderer;
use super::quad::{COORD_MODE_REPROJECTED, QuadDisplay, storage_buffer_at_least};

/// What a reprojected heatmap reads (`quad.wgsl` `table_uv`): `nx` × `ny` nodes,
/// the data's u per node, and its v per node followed by one flag per cell;
/// over the quad, or in a GPU display as `display` says.
pub struct Table<'a> {
    pub nx: u32,
    pub ny: u32,
    pub u: &'a [f32],
    pub v: &'a [f32],
    pub display: QuadDisplay,
}

impl HeatmapRenderer {
    /// A heatmap of `matrix_data` drawn through `table` (coord mode 6).
    pub fn new_reprojected(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        matrix_data: &[f32],
        [width, height]: [usize; 2],
        table: &Table<'_>,
    ) -> Self {
        let x = storage_buffer_at_least(device, "Heatmap Table U", table.u, 4096);
        let y = storage_buffer_at_least(device, "Heatmap Table V", table.v, 4096);
        let lookups = [(x, table.nx), (y, table.ny)];
        let mode = COORD_MODE_REPROJECTED;
        let renderer = Self::assemble(
            device,
            target_format,
            matrix_data,
            [width, height],
            lookups,
            mode,
        );
        renderer.set_display(table.display);
        renderer
    }

    fn set_display(&self, display: QuadDisplay) {
        if let Ok(mut d) = self.display.write() {
            *d = display;
        }
    }

    /// Turns its display about another centre (radians): the orthographic
    /// view following the pan, its table and box unchanged.
    pub fn set_display_centre(&self, centre: [f32; 2]) {
        if let Ok(mut d) = self.display.write() {
            d.centre = centre;
        }
    }

    /// Whether it draws through a table (`new_reprojected`).
    pub fn is_reprojected(&self) -> bool {
        self.reprojected
    }

    /// Where its quad sits on the plot (`[u0, v0, u1, v1]`; the whole plot for
    /// a plot's renderer until a view table places it, `app::reprojection`).
    pub fn tile_bounds(&self) -> [f32; 4] {
        *self.tile_bounds.read().unwrap_or_else(|p| p.into_inner())
    }

    /// Places its quad at `bounds` of the plot.
    pub fn set_tile_bounds(&self, bounds: [f32; 4]) {
        *self.tile_bounds.write().unwrap_or_else(|p| p.into_inner()) = bounds;
    }

    /// Draws through `table` from now on, rewritten in place; `false` when it
    /// draws through none or `table` outgrows its buffers.
    pub fn update_table(&self, queue: &wgpu::Queue, table: &Table<'_>) -> bool {
        let fits = |b: &wgpu::Buffer, v: &[f32]| std::mem::size_of_val(v) as u64 <= b.size();
        let (x, y) = (&self.coord_x_buffer, &self.coord_y_buffer);
        if !self.reprojected || !fits(x, table.u) || !fits(y, table.v) {
            return false;
        }
        super::common::safe_write_buffer(queue, x, table.u, "HeatmapRenderer::update_table");
        super::common::safe_write_buffer(queue, y, table.v, "HeatmapRenderer::update_table");
        self.lut_size_x.store(table.nx, Ordering::Relaxed);
        self.lut_size_y.store(table.ny, Ordering::Relaxed);
        self.set_display(table.display);
        true
    }
}
