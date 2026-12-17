//! The surface in the display (`plans/PROJECTION_CHOICE_PLAN.md` phase 7):
//! like the sphere it places each cell's corners in its vertex shader, from
//! the data's u/v through the globe table to lon/lat, then through the
//! display (`surface_display.wgsl`). A display only the CPU projects gets a
//! table of its x/y instead (`plane_table`), and its 3D coastlines
//! vertices projected here (`surface_coastlines`).

use super::{GlobeTable, Mapping, Reprojection};
use crate::plots::SurfaceDisplay;

/// A plane-table node with no display x/y: far outside any box, so a cell
/// touching it is culled.
const OFF_PLANE: f32 = 1e30;
/// Share of the box's width past which a projected coastline segment is cut.
const MAX_JUMP: f64 = 0.5;

/// `globe`'s nodes in `mapping`'s display x/y (`lon` holding x, `lat` y).
pub(super) fn plane_table(mapping: &Mapping, globe: &GlobeTable) -> GlobeTable {
    let (lon, lat) = (globe.lon.iter().zip(&globe.lat))
        .map(|(&lon, &lat)| {
            let (lon, lat) = (f64::from(lon).to_degrees(), f64::from(lat).to_degrees());
            let xy = (lat.abs() <= 90.0).then(|| mapping.from_lon_lat(lon, lat));
            match xy.flatten() {
                Some((x, y)) => (x as f32, y as f32),
                None => (0.0, OFF_PLANE),
            }
        })
        .unzip();
    GlobeTable { lon, lat }
}

impl Reprojection {
    /// The table the surface places its cells through: lon/lat, or the
    /// display's x/y when only the CPU projects it.
    pub fn surface_table(&self) -> &GlobeTable {
        self.plane.as_ref().unwrap_or(&self.globe)
    }

    /// Coastline polylines `verts` (lon/lat degrees, NaN-separated) as the 3D
    /// coastlines over the surface take them when only the CPU projects the
    /// display: a line list in its x/y, cut where it tears. `None` when the
    /// shaders project them (`coastline_3d_display.wgsl`).
    pub fn surface_coastlines(&self, verts: &[f32]) -> Option<Vec<f32>> {
        self.plane.as_ref()?;
        let width = self.bounds.lon[1] - self.bounds.lon[0];
        let degrees = crate::plots::expand_coastline_line_list(verts);
        let to_display = |lon, lat| self.mapping.from_lon_lat(lon, lat);
        Some(super::coast::project_line_list(
            &degrees,
            to_display,
            MAX_JUMP * width,
        ))
    }

    /// The display the surface is drawn in, spanning the quad's box.
    pub fn surface_display(&self) -> SurfaceDisplay {
        let b = self.bounds;
        let display_box = [b.lon[0], b.lat[1], b.lon[1], b.lat[0]].map(|v| v as f32);
        let gpu = self.mapping.gpu();
        let kind = match gpu {
            Some(gpu) => gpu.kind(),
            None if self.plane.is_some() => SurfaceDisplay::PLANE,
            None => 0,
        };
        SurfaceDisplay {
            kind,
            display_box,
            centre: gpu.map_or([0.0; 2], |g| g.centre()),
        }
    }
}
