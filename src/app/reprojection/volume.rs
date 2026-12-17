//! The volume in the display (`plans/PROJECTION_CHOICE_PLAN.md` phase 8): a
//! volume's box (dense or bricked) spans the display's box in x and y, each
//! raymarch sample reading its data u/v through the heatmap's table
//! (`plots/volume/display_table.rs`, `shaders/volume/reproject.wgsl`); a
//! bricked volume's brick choice skips the frustum there
//! (`volume_lod/select.rs` `View::displayed`).
//!
//! shortcut: x/y taken as evenly spaced (as the volume draws its voxels),
//! irregular coordinates unchecked.

use super::Reprojection;
use crate::app::OctantApp;
use crate::plots;

impl OctantApp {
    /// Whether the base layer's volume could be drawn in a display: loaded.
    pub(super) fn volume_reprojectable(&self) -> bool {
        self.layers.base.data.volume.is_some()
    }

    /// The base layer's volume renderers: dense and bricked.
    fn volume_renderers(&self) -> impl Iterator<Item = &plots::volume::VolumeRenderer> {
        let r = &self.layers.base.renderers;
        [r.volume.as_deref(), r.volume_bricked.as_deref()]
            .into_iter()
            .flatten()
    }

    /// The reprojection the base layer's volume draws through.
    pub(crate) fn volume_reprojection(&self) -> Option<&Reprojection> {
        self.base_reprojection()
            .filter(|_| self.volume_renderers().any(|v| v.is_reprojected()))
    }

    /// Gives the base layer's volumes the reprojection's table, or takes it
    /// away (each frame; the same table again only updates its display).
    pub(super) fn sync_volume_display(&self) {
        let Some(rs) = self.wgpu_render_state.as_ref() else {
            return;
        };
        let drawn = self
            .volume_reprojectable()
            .then(|| self.base_reprojection());
        let table = drawn.flatten().map(|r| r.table.as_heatmap());
        for volume in self.volume_renderers() {
            volume.sync_display_table(&rs.device, &rs.queue, table.as_ref());
        }
    }
}

/// Width over height of `r`'s box: the volume's x over y in a display.
pub(crate) fn box_aspect(r: &Reprojection) -> f32 {
    let b = r.bounds;
    (((b.lon[1] - b.lon[0]) / (b.lat[1] - b.lat[0])).abs() as f32).max(0.01)
}
