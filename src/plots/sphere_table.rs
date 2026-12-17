//! A sphere drawn from projected data (`app/reprojection/globe.rs`): its cells
//! placed through a table over the data's u/v in its coordinate buffers
//! (coord mode 6, `sphere.wgsl` `globe_lon_lat`).

use super::mesh::Mesh3DRenderer;

/// The sphere's coord mode placing cells through a table (`app/reprojection`).
pub(super) const COORD_MODE_REPROJECTED: u32 = 6;
/// Nodes per side of a reprojected sphere's table (`sphere.wgsl` `GLOBE_NODES`).
pub const SPHERE_TABLE_NODES: usize = 257;

impl Mesh3DRenderer {
    /// A sphere of `matrix_data` placing its cells through a table of
    /// `SPHERE_TABLE_NODES`² nodes over the data's u/v: each node's longitude
    /// (`lon`) and latitude (`lat`) in radians (coord mode 6).
    pub fn new_sphere_reprojected(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        matrix_data: &[f32],
        [width, height]: [usize; 2],
        [lon, lat]: [&[f32]; 2],
    ) -> Self {
        Self {
            reprojected: true,
            ..Self::new_sphere_with_coords(
                device,
                target_format,
                matrix_data,
                width,
                height,
                Some(lon),
                Some(lat),
            )
        }
    }

    /// Places its cells through a new table from now on, rewritten in place;
    /// `false` when it places none or the table outgrows its buffers.
    pub fn update_table(&self, queue: &wgpu::Queue, [lon, lat]: [&[f32]; 2]) -> bool {
        let fits = |b: &wgpu::Buffer, v: &[f32]| v.len() as u64 * 4 <= b.size();
        let (x, y) = (&self.coord_x_buffer, &self.coord_y_buffer);
        if !self.reprojected || !fits(x, lon) || !fits(y, lat) {
            return false;
        }
        self.inputs.data_changed();
        super::common::safe_write_buffer(queue, x, lon, "Mesh3DRenderer::update_table");
        super::common::safe_write_buffer(queue, y, lat, "Mesh3DRenderer::update_table");
        true
    }
}
