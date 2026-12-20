//! Where the 2D coastlines go under Native, over projected data drawn in its
//! own CRS: on its plotted cell edges, in its units (or Goode's sphere radii).

use std::sync::Arc;

use super::DisplayProjection;
use crate::app::OctantApp;
use crate::data::crs::Crs;
use crate::data::crs::igh::Igh;
use crate::plots::PlotType;

impl OctantApp {
    /// Under Native, a heatmap of projected data on a regular grid: its CRS and
    /// its plotted cell edges in the CRS's units, `[left, right, bottom, top]`,
    /// where the 2D coastlines, projected into that CRS, are placed.
    pub(super) fn native_space(&self) -> Option<(Arc<Crs>, [f64; 4])> {
        if self.geo.display_projection != DisplayProjection::Native {
            return None;
        }
        // Only for a one-level regular grid (`drawable_grid`).
        let crs = self.projected_crs(PlotType::Heatmap)?;
        let (x0, x1) = self.plotted_cell_edges(self.get_spatial_dim_index(0))?;
        let (y0, y1) = self.plotted_cell_edges(self.get_spatial_dim_index(1))?;
        Some((crs, [x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1)]))
    }

    /// `native_space`'s cell edges.
    pub(crate) fn native_coastline_edges(&self) -> Option<[f64; 4]> {
        self.native_space().map(|(_, edges)| edges)
    }

    /// Under Native, what the 2D coastlines need: worked out once a frame by
    /// `sync_display_coastlines` (`DisplayCoastlines::native`).
    pub(crate) fn native_coast(&self) -> Option<NativeCoast> {
        let (crs, [left, right, bottom, top]) = self.native_space()?;
        let Some(igh) = Igh::from_proj4(&crs.proj4) else {
            let bounds = [left, right, bottom, top];
            let proj4 = Arc::clone(&crs.proj4);
            return Some(NativeCoast {
                proj4,
                bounds,
                goode_lon_0: None,
            });
        };
        // Goode is projected on the unit sphere by the shaders: its bounds in
        // its sphere's radii from its origin.
        let (radius, lon_0, (x0, y0)) = igh.frame();
        let x = |v: f64| (v - x0) / radius;
        let y = |v: f64| (v - y0) / radius;
        Some(NativeCoast {
            proj4: Arc::clone(&crs.proj4),
            bounds: [x(left), x(right), y(bottom), y(top)],
            goode_lon_0: Some(lon_0),
        })
    }
}

/// The 2D coastlines over a heatmap of projected data drawn in its own CRS.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NativeCoast {
    /// The CRS they are projected into on the CPU (all but Goode).
    pub proj4: Arc<str>,
    /// Where they are placed, `[left, right, bottom, top]`: the plotted cell
    /// edges in the CRS's units, or in Goode's sphere radii.
    pub bounds: [f64; 4],
    /// Goode's central meridian (radians): then the vertex shader projects
    /// them (`goode.wgsl`).
    pub goode_lon_0: Option<f64>,
}
