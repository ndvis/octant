//! The point cloud drawn in a display (`plans/PROJECTION_CHOICE_PLAN.md`
//! phase 9, `shaders/point_cloud_display.wgsl`): its points placed as the
//! reprojected surface places its cells, through the globe table (or the
//! display's x/y, [`SurfaceDisplay::PLANE`]) in two storage buffers.

use std::sync::Mutex;

use super::point_cloud::{PointCloudRenderer, PointCloudUniforms};
use super::{SPHERE_TABLE_NODES, SurfaceDisplay};

/// The point cloud shader, placing points in a display when given one.
pub(crate) const POINT_CLOUD_WGSL: &str = crate::assemble_plot_shader!(concat!(
    include_str!("shaders/point_cloud.wgsl"),
    "\n",
    include_str!("shaders/common/display.wgsl"),
    "\n",
    include_str!("shaders/common/globe.wgsl"),
    "\n",
    include_str!("shaders/surface_display.wgsl"),
    "\n",
    include_str!("shaders/point_cloud_display.wgsl")
));

/// The table a point cloud is placed through (its buffers' address and
/// length, to write a new one only once) and the display.
#[derive(Default)]
pub(super) struct DisplayState {
    key: Option<(usize, usize)>,
    display: Option<SurfaceDisplay>,
}

pub(super) type DisplaySlot = Mutex<DisplayState>;

/// The globe table's two buffers (longitudes, latitudes), sized for a whole
/// table and zeroed until one is written.
pub(super) fn globe_buffers(device: &wgpu::Device) -> [wgpu::Buffer; 2] {
    let size = (SPHERE_TABLE_NODES * SPHERE_TABLE_NODES * 4) as u64;
    ["Point Cloud Globe Lon", "Point Cloud Globe Lat"].map(|label| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    })
}

impl PointCloudRenderer {
    /// Places the points through `table` (`SPHERE_TABLE_NODES`² nodes: lon,
    /// lat in radians, or display x/y under `SurfaceDisplay::PLANE`) in its
    /// display from now on, or in the data's own box without one. The same
    /// table again only takes the display (an orthographic turn).
    pub fn set_display(&self, queue: &wgpu::Queue, table: Option<([&[f32]; 2], SurfaceDisplay)>) {
        let mut state = self.display.lock().unwrap_or_else(|p| p.into_inner());
        let key = table.map(|([lon, _], _)| (lon.as_ptr() as usize, lon.len()));
        let display = table.map(|(_, d)| d);
        if state.key == key && state.display == display {
            return;
        }
        if state.key != key
            && let Some(([lon, lat], _)) = table
        {
            let write = |buffer, values| {
                super::common::safe_write_buffer(queue, buffer, values, "PointCloud::set_display")
            };
            if !(write(&self.globe[0], lon) && write(&self.globe[1], lat)) {
                *state = DisplayState::default();
                self.inputs.data_changed();
                return;
            }
        }
        *state = DisplayState { key, display };
        self.inputs.data_changed();
    }

    /// Whether it is placed in a display.
    pub fn is_reprojected(&self) -> bool {
        let state = self.display.lock().unwrap_or_else(|p| p.into_inner());
        state.display.is_some()
    }

    /// `u` with the display's fields, when placed in one.
    pub(super) fn with_display(&self, mut u: PointCloudUniforms) -> PointCloudUniforms {
        let state = self.display.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(d) = state.display {
            u.display_box = d.display_box;
            u.display_centre = [d.centre[0], d.centre[1], 0.0, 0.0];
            u.display_kind = [d.kind, 1, 0, 0];
        }
        u
    }
}
