//! The gridded point cloud in the display (`plans/PROJECTION_CHOICE_PLAN.md`
//! phase 9): each point placed as the surface places its cells, through the
//! reprojection's globe table (or its display x/y for a display only the
//! CPU projects) into the display's box (`plots/point_cloud_display.rs`).
//! Its volume reprojects as the volume's does (`volume.rs`).

use super::Reprojection;
use crate::app::OctantApp;

impl OctantApp {
    /// The reprojection the base layer's point cloud is placed through.
    pub(crate) fn point_cloud_reprojection(&self) -> Option<&Reprojection> {
        let points = self.layers.base.renderers.point_cloud.as_ref();
        self.base_reprojection()
            .filter(|_| points.is_some_and(|p| p.is_reprojected()))
    }

    /// Gives the base layer's point cloud the reprojection's table, or takes
    /// it away (each frame; the same table again only updates its display).
    pub(super) fn sync_point_cloud_display(&self) {
        let (Some(rs), Some(points)) = (
            self.wgpu_render_state.as_ref(),
            self.layers.base.renderers.point_cloud.as_ref(),
        ) else {
            return;
        };
        let drawn = self
            .volume_reprojectable()
            .then(|| self.base_reprojection());
        let table = drawn.flatten().map(|r| {
            let t = r.surface_table();
            ([t.lon.as_slice(), t.lat.as_slice()], r.surface_display())
        });
        points.set_display(&rs.queue, table);
    }
}
