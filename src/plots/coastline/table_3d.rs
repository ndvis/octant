//! 3D coastlines over a reprojected sphere (`app/reprojection`): their heights
//! read through the heatmap's table (lon/lat to the data's u/v) in their
//! coordinate buffers (coord mode 6, `coastline_3d.wgsl` `coast_table_uv`).

use super::renderer_3d::Coastline3DRenderer;

/// The coord mode reading heights through a table.
pub(super) const COORD_MODE_REPROJECTED: u32 = 6;

impl Coastline3DRenderer {
    /// Coastlines whose heights read `values` (`width` x `height`) through
    /// `table` (`plots::HeatmapTable`, over the lon/lat bounds they are given).
    pub fn new_reprojected(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        coastline_vertices: &[f32],
        values: &[f32],
        [width, height]: [usize; 2],
        table: &crate::plots::HeatmapTable<'_>,
    ) -> Self {
        let mut renderer = Self::new(
            device,
            target_format,
            coastline_vertices,
            values,
            width,
            height,
            Some(table.u),
            Some(table.v),
        );
        renderer.table = Some([table.nx, table.ny]);
        renderer
    }
}
