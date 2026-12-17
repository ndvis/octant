//! Which part of the world the graticule covers: the lon/lat box under the
//! visible part of the quad. Longitudes are unwrapped around the view's
//! centre, so a view across the 180th meridian (a display centred elsewhere,
//! `+lon_0=150`, or a turned globe) gets a narrow box, e.g. 170..200, and so
//! a fine step, instead of the whole -180..180.

use super::Reprojection;
use super::graticule::GraticuleKey;
use crate::data::crs::lut::{GeoBounds, sampled_box};

/// Sample steps across the visible part, each way.
const BOX_STEPS: usize = 16;

/// The graticule key of the part of `r`'s quad visible on the canvas.
pub(super) fn visible_key(
    r: &Reprojection,
    plot_rect: egui::Rect,
    canvas_rect: egui::Rect,
) -> Option<GraticuleKey> {
    let visible = plot_rect.intersect(canvas_rect);
    if visible.width() <= 1.0 || visible.height() <= 1.0 {
        return None;
    }
    let frac = |p: egui::Pos2| {
        let t = (p - plot_rect.min) / plot_rect.size();
        (t.x.clamp(0.0, 1.0), t.y.clamp(0.0, 1.0))
    };
    let (west, north) = r.box_point(frac(visible.min));
    let (east, south) = r.box_point(frac(visible.max));
    let part = GeoBounds {
        lon: [west, east],
        lat: [south, north],
    };
    Some(GraticuleKey::of(lon_lat_box(r, part)?))
}

/// The lon/lat box under the display box `part`, from `BOX_STEPS + 1`²
/// points, longitudes unwrapped around the centre's, padded by one sample
/// step, kept within `lon_limits` and the poles.
pub(super) fn lon_lat_box(r: &Reprojection, part: GeoBounds) -> Option<GeoBounds> {
    let mid = |a: [f64; 2]| 0.5 * (a[0] + a[1]);
    let centre = r.mapping.to_lon_lat(mid(part.lon), mid(part.lat));
    let to_lon_lat = |x, y| {
        let (lon, lat) = r.mapping.to_lon_lat(x, y)?;
        Some((centre.map_or(lon, |(c, _)| near_centre(lon, c)), lat))
    };
    let (lon, lat) = sampled_box(part.lon, part.lat, BOX_STEPS, to_lon_lat)?;
    let [west, east] = lon_limits(lon);
    let pad = |r: [f64; 2], [min, max]: [f64; 2]| {
        let step = (r[1] - r[0]) / BOX_STEPS as f64;
        [(r[0] - step).max(min), (r[1] + step).min(max)]
    };
    (lon[0] < lon[1] && lat[0] < lat[1]).then(|| GeoBounds {
        lon: pad(lon, [west, east]),
        lat: pad(lat, [-90.0, 90.0]),
    })
}

/// `lon` moved by a whole turn to within 180° of `centre` (180° away kept).
fn near_centre(lon: f64, centre: f64) -> f64 {
    match lon - centre {
        d if d > 180.0 => lon - 360.0,
        d if d < -180.0 => lon + 360.0,
        _ => lon,
    }
}

/// The longitudes a box spanning `lon` may cover: -180..180 when it lies
/// within them (as every view of a display centred on 0° does), else a turn
/// around its middle.
pub(super) fn lon_limits(lon: [f64; 2]) -> [f64; 2] {
    if lon[0] >= -180.0 && lon[1] <= 180.0 {
        return [-180.0, 180.0];
    }
    let mid = 0.5 * (lon[0] + lon[1]);
    [mid - 180.0, mid + 180.0]
}

#[cfg(test)]
#[path = "graticule_window_tests.rs"]
mod tests;
