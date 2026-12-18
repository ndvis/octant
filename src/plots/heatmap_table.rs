//! A heatmap drawn in lon/lat (`app/reprojection`): the quad spans a lon/lat box
//! and reads the data through a table in its coordinate buffers (coord mode 6).

use super::heatmap::HeatmapRenderer;
use super::quad::{COORD_MODE_REPROJECTED, storage_buffer_at_least};

/// What a reprojected heatmap reads (`quad.wgsl` `table_uv`): `nx` × `ny` nodes,
/// the data's u per node, and its v per node followed by one flag per cell.
pub struct Table<'a> {
    pub nx: u32,
    pub ny: u32,
    pub u: &'a [f32],
    pub v: &'a [f32],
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
        Self::assemble(
            device,
            target_format,
            matrix_data,
            [width, height],
            lookups,
            mode,
        )
    }
}
