//! The 2D coastlines in the display a heatmap is drawn in
//! (`plans/PROJECTION_CHOICE_PLAN.md` phases 3 and 3b): a GPU display projects
//! the lon/lat polylines in the vertex shader (`coastline.wgsl`); any other
//! display gets them projected here on the CPU, cut where it tears them apart,
//! cached per display and level of detail. Every display gets coastlines.

use std::sync::Arc;

use crate::app::OctantApp;
use crate::data::crs::lut::GeoBounds;
use crate::plots::coastline::CoastlineDisplay;
use crate::plots::{CoastlineLod, PlotType, expand_coastline_line_list};

/// Share of the display's world width past which a projected segment is cut: a
/// segment that long jumped across a seam or an interruption. The world's, not
/// the data's box, so a line suits every dataset in that display.
pub(super) const MAX_JUMP: f64 = 0.5;

/// What the 2D coastline renderer holds, and the last projected line list.
#[derive(Default)]
pub struct DisplayCoastlines {
    /// The current level's lon/lat polylines when they came from a fetch (the
    /// browser does not keep finer levels to load them again).
    lon_lat: Option<Arc<[f32]>>,
    /// The display the renderer's vertices are in; `None` for lon/lat.
    shown: Option<Arc<str>>,
    /// The last projected line lists (newest last) and what they were projected for.
    projected: Vec<(Arc<str>, CoastlineLod, Arc<[f32]>)>,
}

impl DisplayCoastlines {
    /// The renderer now holds the lon/lat polylines `verts` of a new level.
    pub fn arrived(&mut self, verts: &[f32]) {
        self.lon_lat = Some(verts.into());
        self.shown = None;
    }

    /// Whether the renderer's vertices are display x/y.
    pub fn projected(&self) -> bool {
        self.shown.is_some()
    }
}

/// The line list `[x0, y0, x1, y1, ...]` of lon/lat `line` (a line list in
/// degrees, split at the antimeridian) through `to_display`: segments with an
/// end it cannot project (the far side of an orthographic globe) are dropped,
/// and those longer than `max_jump` (display units) are cut.
pub fn project_line_list(
    line: &[f32],
    to_display: impl Fn(f64, f64) -> Option<(f64, f64)>,
    max_jump: f64,
) -> Vec<f32> {
    let mut out = Vec::with_capacity(line.len());
    let point = |lon: f32, lat: f32| to_display(f64::from(lon), f64::from(lat));
    let (segments, _) = line.as_chunks::<4>();
    for &[lon0, lat0, lon1, lat1] in segments {
        let (Some(a), Some(b)) = (point(lon0, lat0), point(lon1, lat1)) else {
            continue;
        };
        if (b.0 - a.0).hypot(b.1 - a.1) > max_jump {
            continue;
        }
        out.extend([a.0, a.1, b.0, b.1].map(|v| v as f32));
    }
    out
}

/// Projected line lists kept: every level of detail of one display.
const CACHED_LINES: usize = 3;

/// The display's whole world's width (its x units); the data box's when the
/// world has no box.
pub(super) fn world_width(r: &super::Reprojection) -> f64 {
    let world = GeoBounds {
        lon: [-180.0, 180.0],
        lat: [-90.0, 90.0],
    };
    let b = r.mapping.display_box(world).unwrap_or(r.bounds);
    b.lon[1] - b.lon[0]
}

impl OctantApp {
    /// What the 2D coastlines' vertices are placed in
    /// (`plots::CoastlineUniforms::display`).
    pub(crate) fn coastline_2d_display(&self) -> CoastlineDisplay {
        if self.coastline_2d.projected() {
            return CoastlineDisplay::CPU;
        }
        let gpu = self.base_reprojection().and_then(|r| r.mapping.gpu());
        gpu.map_or_else(CoastlineDisplay::default, CoastlineDisplay::gpu)
    }

    /// Puts the 2D coastline renderer's vertices in the display the base
    /// heatmap is drawn in, when coastlines are shown over it.
    pub(crate) fn sync_display_coastlines(&mut self, plot_type: PlotType) {
        if plot_type != PlotType::Heatmap || !self.draws_coastlines(plot_type) {
            return;
        }
        let (Some(renderer), Some(rs)) = (&self.coastline_renderer, &self.wgpu_render_state) else {
            return;
        };
        let reprojection = self.layers.base.data.reprojection.ready.as_deref();
        // Only displays composed on the CPU need their vertices projected here.
        let wanted = reprojection
            .filter(|r| r.mapping.composed())
            .and_then(|r| r.key.display.as_ref());
        let state = &mut self.coastline_2d;
        if state.shown.as_ref() == wanted {
            return;
        }
        let lod = self.coastline_current_lod;
        let lon_lat = state.lon_lat.clone();
        let source =
            || lon_lat.unwrap_or_else(|| crate::plots::load_coastline_sync(lod).as_slice().into());
        match (wanted, reprojection) {
            (Some(display), Some(r)) => {
                let cached = (state.projected.iter()).find(|(d, l, _)| d == display && *l == lod);
                let line = match cached {
                    Some((_, _, line)) => Arc::clone(line),
                    None => {
                        // shortcut: projected on the UI thread (the 10 m level takes a
                        // noticeable moment); move it off the frame if that shows.
                        let degrees = expand_coastline_line_list(&source());
                        let to_display = |lon, lat| r.mapping.display_xy(lon, lat);
                        let jump = MAX_JUMP * world_width(r);
                        let line: Arc<[f32]> = project_line_list(&degrees, to_display, jump).into();
                        if state.projected.len() >= CACHED_LINES {
                            state.projected.remove(0);
                        }
                        state
                            .projected
                            .push((Arc::clone(display), lod, Arc::clone(&line)));
                        line
                    }
                };
                renderer.swap_line_list(&rs.device, &rs.queue, &line);
            }
            _ => renderer.swap_vertices(&rs.device, &rs.queue, &source()),
        }
        state.shown = wanted.cloned();
    }
}

#[cfg(test)]
mod tests {
    use super::{expand_coastline_line_list, project_line_list};
    use crate::data::crs::projection::Projection;

    fn projection(proj4: &str) -> Projection {
        Projection::from_proj4(proj4).unwrap_or_else(|| panic!("no projection {proj4}"))
    }

    /// A polyline along latitude `lat` through longitudes `lons`.
    fn along(lat: f32, lons: impl Iterator<Item = f32>) -> Vec<f32> {
        lons.flat_map(|lon| [lon, lat]).collect()
    }

    #[test]
    fn no_segment_crosses_robinsons_seam() {
        let robin = projection("+proj=robin +datum=WGS84 +units=m +no_defs");
        let half = robin.forward(180.0, 0.0).map_or(0.0, |p| p.0);
        // Eastwards across the antimeridian (162..198), and westwards at 40°S.
        let east = |k: usize| 162.0 + 5.0 * k as f32;
        let mut stream = along(
            10.0,
            (0..8).map(|k| east(k) - if east(k) > 180.0 { 360.0 } else { 0.0 }),
        );
        stream.extend([f32::NAN, f32::NAN]);
        stream.extend(along(-40.0, [-175.0, 175.0, 165.0].into_iter()));
        let degrees = expand_coastline_line_list(&stream);
        let line = project_line_list(&degrees, |lon, lat| robin.forward(lon, lat), half);
        let (segments, _) = line.as_chunks::<4>();
        // 7 + 1 split, then 2 + 1 split.
        assert_eq!(segments.len(), 11, "{segments:?}");
        for &[x0, _, x1, _] in segments {
            assert!((x1 - x0).abs() < half as f32 / 2.0, "{x0} → {x1}");
        }
        // The crossings end at the seam (its x at their latitude), on both sides.
        let seam = |lat: f64| robin.forward(180.0, lat).map_or(0.0, |p| p.0) as f32;
        let (n10, s40) = (seam(10.0), seam(-40.0));
        let at_seam = |x: f32| [n10, s40].iter().any(|s| (x.abs() - s).abs() < 1.0);
        let ends = segments
            .iter()
            .flat_map(|s| [s[0], s[2]])
            .filter(|&x| at_seam(x))
            .count();
        assert_eq!(ends, 4);
    }

    #[test]
    fn the_far_side_of_an_orthographic_globe_is_dropped() {
        let ortho = projection("+proj=ortho +lat_0=0 +lon_0=0 +datum=WGS84 +units=m +no_defs");
        let equator = along(0.0, (0..36).map(|k| -175.0 + 10.0 * k as f32));
        let degrees = expand_coastline_line_list(&equator);
        let line = project_line_list(&degrees, |lon, lat| ortho.forward(lon, lat), f64::INFINITY);
        let (segments, _) = line.as_chunks::<4>();
        // -85..85: 18 points on the near side, 17 segments between them.
        assert_eq!(segments.len(), 17, "{segments:?}");
        let r = 6_378_137.0_f32;
        assert!(
            segments.iter().flatten().all(|v| v.abs() <= r),
            "{segments:?}"
        );
    }
}
