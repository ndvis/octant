//! What a resting view shows of the plotted quad, for its detail tile: the
//! fractions along x and y and the screen pixels over them (on the sphere
//! `sphere_view.rs`; drawn in lon/lat, the data under the view).

use super::geometry::pixels_over;
use crate::app::OctantApp;
use crate::app::pipeline::paint_layer::CanvasView;
use crate::plots::PlotType;

/// Fractions of the plotted quad shown along x and y.
type Shown = [(f64, f64); 2];

impl OctantApp {
    /// The fractions of the plotted quad's x and y a resting `view` reads, and
    /// the screen pixels over them.
    pub(super) fn visible_fractions(
        &self,
        plot_type: PlotType,
        view: &CanvasView,
    ) -> Option<(Shown, [u32; 2])> {
        let [px_w, px_h] = self.ui.layout.canvas_px;
        // The sphere reads more longitudes than the screen spans (poles,
        // seams), at the screen's density (`SphereWindow`).
        if plot_type == PlotType::Sphere {
            let aspect = crate::plots::common::compute_aspect_ratio(&view.plot_rect);
            let camera = self.view.nav.orbit_camera(PlotType::Sphere, aspect);
            // Placed through the CRS: the data under the cap, its bounding box.
            if let Some(r) = self.sphere_reprojection() {
                let cap = super::sphere_cap::visible_cap(&camera)?;
                return sphere_reprojected(r, &cap, [px_w, px_h]);
            }
            let m = self.layers.base.data.matrix.as_ref()?;
            let w = super::sphere_view::visible_uv(&camera, &m.grid, (m.width, m.height))?;
            let px = [
                pixels_over(px_w, w.u, w.read_u),
                pixels_over(px_h, w.v, w.v),
            ];
            return Some(([w.read_u, w.v], px));
        }
        let (u, v) = crate::data::ViewportResampler::compute_visible_data_bounds(
            view.pan,
            view.zoom,
            view.aspect_scale,
        );
        let px = [pixels_over(px_w, u, u), pixels_over(px_h, v, v)];
        // Drawn in lon/lat: the data under the view, its bounding box, and the
        // pixel budget scaled for local rotation/shear (clamped to <= 2x).
        match self.base_reprojection() {
            Some(r) => {
                let shown = r.data_window(u, v)?;
                Some((shown, reprojected_px(r, (u, v), shown, px)))
            }
            None => Some(([u, v], px)),
        }
    }
}

/// The data under a reprojected sphere's `cap` (its bounding box), and the
/// screen pixels over it: the canvas `px` scaled by the part of the cap's
/// longitudes (at its equatorward edge) and latitudes the data's lon/lat box covers.
fn sphere_reprojected(
    r: &crate::app::reprojection::Reprojection,
    cap: &super::sphere_cap::Cap,
    [px_w, px_h]: [u32; 2],
) -> Option<(Shown, [u32; 2])> {
    let lon = (cap.center_lon - cap.poleward, cap.center_lon + cap.poleward);
    let deg = |(a, b): (f64, f64)| (a.to_degrees(), b.to_degrees());
    let shown = r.data_window_lon_lat(deg(lon), deg(cap.lat))?;
    let [(u0, u1), (v0, v1)] = shown;
    let (lon_b, lat_b) = (r.bounds.lon, r.bounds.lat);
    let lon_frac = (u1 - u0) * (lon_b[1] - lon_b[0]).to_radians() / (2.0 * cap.equatorward);
    let lat_frac = (v1 - v0) * (lat_b[1] - lat_b[0]).to_radians() / (cap.lat.1 - cap.lat.0);
    let px = [
        pixels_over(px_w, (0.0, 1.0), (0.0, lon_frac.min(1.0))),
        pixels_over(px_h, (0.0, 1.0), (0.0, lat_frac.min(1.0))),
    ];
    Some((shown, px))
}

/// Scales `px` by the local Jacobian at the view centre so rotated/sheared
/// reprojected tiles pick a level matching screen density, clamped to `[1x, 2x]`.
fn reprojected_px(
    r: &crate::app::reprojection::Reprojection,
    (u, v): ((f64, f64), (f64, f64)),
    shown: Shown,
    px: [u32; 2],
) -> [u32; 2] {
    const PROBE_PX: f64 = 16.0;
    let (uc, vc) = (0.5 * (u.0 + u.1), 0.5 * (v.0 + v.1));
    let du = (u.1 - u.0) * (PROBE_PX / f64::from(px[0].max(1)));
    let dv = (v.1 - v.0) * (PROBE_PX / f64::from(px[1].max(1)));
    let (Some(c), Some(rx), Some(ry)) = (
        r.data_uv((uc as f32, vc as f32)),
        r.data_uv(((uc + du) as f32, vc as f32)),
        r.data_uv((uc as f32, (vc + dv) as f32)),
    ) else {
        return px;
    };
    let step = |a: f32, b: f32, o: f32| f64::from((a - o).abs().max((b - o).abs())) / PROBE_PX;
    let scale = |span: f64, per_px: f64, p: u32| -> u32 {
        if per_px <= 0.0 || !per_px.is_finite() {
            return p;
        }
        (span / per_px)
            .clamp(f64::from(p), f64::from(p) * 2.0)
            .round() as u32
    };
    [
        scale(shown[0].1 - shown[0].0, step(rx.0, ry.0, c.0), px[0]),
        scale(shown[1].1 - shown[1].0, step(rx.1, ry.1, c.1), px[1]),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::sphere_cap::Cap;
    use crate::app::reprojection::{DataEdges, Reprojection, ReprojectionKey};

    /// A Sentinel-2 tile in UTM 36N (about 1.5° by 1° of lon/lat).
    fn utm_tile() -> Reprojection {
        let key = ReprojectionKey {
            proj4: "+proj=utm +zone=36 +datum=WGS84 +units=m +no_defs".into(),
            edges: DataEdges {
                left: 300_000.0,
                right: 409_800.0,
                top: 5_600_040.0,
                bottom: 5_490_240.0,
            },
            display: None,
            geographic: false,
        };
        Reprojection::build(key, [64, 32]).unwrap_or_else(|| panic!("no reprojection"))
    }

    /// A cap centred on the tile, `half` radians across from its centre each way.
    fn cap_over(r: &Reprojection, half: f64) -> Cap {
        let (lon, lat) = r
            .lon_lat_at((0.5, 0.5))
            .unwrap_or_else(|| panic!("no centre"));
        let (lon, lat) = (lon.to_radians(), lat.to_radians());
        Cap {
            center_lon: lon,
            lat: (lat - half, lat + half),
            poleward: half,
            equatorward: half,
        }
    }

    #[test]
    fn a_small_tile_gets_the_pixels_it_covers() {
        let r = utm_tile();
        let (shown, px) = super::sphere_reprojected(&r, &cap_over(&r, 0.1), [1000, 1000])
            .unwrap_or_else(|| panic!("no window"));
        assert_eq!(shown, [(0.0, 1.0), (0.0, 1.0)]);
        let span = |b: [f64; 2]| (b[1] - b[0]).to_radians();
        let want = |s: f64| (1000.0 * s / 0.2).round() as u32;
        assert_eq!(px, [want(span(r.bounds.lon)), want(span(r.bounds.lat))]);
        assert!(px[0] < 200 && px[1] < 200, "{px:?}");
    }

    #[test]
    fn a_tile_filling_the_view_gets_the_whole_canvas() {
        let r = utm_tile();
        let (_, px) = super::sphere_reprojected(&r, &cap_over(&r, 0.002), [1000, 800])
            .unwrap_or_else(|| panic!("no window"));
        assert_eq!(px, [1000, 800]);
    }
}
