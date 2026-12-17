//! The volume in the display (`plans/PROJECTION_CHOICE_PLAN.md` phase 8): a
//! dense volume's box spans the display's box in x and y, each raymarch
//! sample reading its data u/v through the heatmap's table
//! (`plots/volume/display_table.rs`, `shaders/volume/reproject.wgsl`).
//!
//! shortcut: dense volumes only (bricked, multiscale ones keep the data's
//! box until their brick choice reads the table too), and their x/y taken as
//! evenly spaced (as the volume draws its voxels), irregular coordinates
//! unchecked.

use super::Reprojection;
use crate::app::OctantApp;

impl OctantApp {
    /// Whether the base layer's volume could be drawn in a display: dense
    /// (not bricked) and loaded.
    pub(super) fn volume_reprojectable(&self) -> bool {
        let base = &self.layers.base;
        base.data.volume.is_some() && base.renderers.volume_bricked.is_none()
    }

    /// The reprojection the base layer's volume draws through.
    pub(crate) fn volume_reprojection(&self) -> Option<&Reprojection> {
        let volume = self.layers.base.renderers.volume.as_ref();
        self.base_reprojection()
            .filter(|_| volume.is_some_and(|v| v.is_reprojected()))
    }

    /// Gives the base layer's dense volume the reprojection's table, or takes
    /// it away (each frame; the same table again only updates its display).
    pub(super) fn sync_volume_display(&self) {
        let (Some(rs), Some(volume)) = (
            self.wgpu_render_state.as_ref(),
            self.layers.base.renderers.volume.as_ref(),
        ) else {
            return;
        };
        let drawn = self
            .volume_reprojectable()
            .then(|| self.base_reprojection());
        let table = drawn.flatten().map(|r| r.table.as_heatmap());
        volume.sync_display_table(&rs.device, &rs.queue, table.as_ref());
    }
}

/// Width over height of `r`'s box: the volume's x over y in a display.
pub(crate) fn box_aspect(r: &Reprojection) -> f32 {
    let b = r.bounds;
    (((b.lon[1] - b.lon[0]) / (b.lat[1] - b.lat[0])).abs() as f32).max(0.01)
}
