//! The composed mapping behind a reprojection's tables
//! (`plans/PROJECTION_CHOICE_PLAN.md`): display x/y → lon/lat (the display's
//! inverse, none in lon/lat) → the data's x/y (its CRS forward), all on the
//! CPU, so no shader learns a projection.

use super::ReprojectionKey;
use crate::data::crs::lut::GeoBounds;
use crate::data::crs::projection::Projection;

/// How far (display units, metres for the presets) a display x/y may land from
/// itself after its inverse and forward: farther, it is off the display's world
/// (the corners of the box around Mollweide's ellipse).
const ROUND_TRIP: f64 = 1.0;
/// Points per side of a lon/lat box sampled for its box in the display.
const BOX_SAMPLES: usize = 64;

/// The data's CRS and the display's.
pub struct Mapping {
    pub source: Projection,
    /// `None` for lon/lat.
    display: Option<Projection>,
    /// The data's west edge when its CRS is lon/lat: its x is read within
    /// 360° east of it (data on 0..360 or past the antimeridian).
    wrap_west: Option<f64>,
}

impl Mapping {
    /// `key`'s mapping; `None` when a proj string does not read.
    pub fn new(key: &ReprojectionKey) -> Option<Self> {
        let display = match key.display {
            Some(proj4) => Some(Projection::from_proj4(proj4)?),
            None => None,
        };
        Some(Self {
            source: Projection::from_proj4(&key.proj4)?,
            display,
            wrap_west: key.geographic.then_some(key.edges.left),
        })
    }

    /// Whether the display is lon/lat.
    pub fn lon_lat_display(&self) -> bool {
        self.display.is_none()
    }

    /// The box in the display's x/y (`lon` holding x, `lat` y) around the
    /// lon/lat box `geo`, from a grid of its points: a whole-globe `geo` gives
    /// the display's world. `geo` itself under a lon/lat display.
    pub fn display_box(&self, geo: GeoBounds) -> Option<GeoBounds> {
        if self.display.is_none() {
            return Some(geo);
        }
        let n = BOX_SAMPLES as f64;
        let at = |r: [f64; 2], k: usize| r[0] + (r[1] - r[0]) * k as f64 / n;
        let mut x = [f64::INFINITY, f64::NEG_INFINITY];
        let mut y = x;
        for j in 0..=BOX_SAMPLES {
            for i in 0..=BOX_SAMPLES {
                let Some((px, py)) = self.from_lon_lat(at(geo.lon, i), at(geo.lat, j)) else {
                    continue;
                };
                x = [x[0].min(px), x[1].max(px)];
                y = [y[0].min(py), y[1].max(py)];
            }
        }
        (x[0] < x[1] && y[0] < y[1]).then_some(GeoBounds { lon: x, lat: y })
    }

    /// The lon/lat (degrees) of a display x/y; `None` off the display's world.
    pub fn to_lon_lat(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let Some(d) = &self.display else {
            return Some((x, y));
        };
        let (lon, lat) = d.inverse(x, y)?;
        let (bx, by) = d.forward(lon, lat)?;
        ((bx - x).hypot(by - y) <= ROUND_TRIP).then_some((lon, lat))
    }

    /// The display x/y of a lon/lat (degrees).
    pub fn from_lon_lat(&self, lon: f64, lat: f64) -> Option<(f64, f64)> {
        match &self.display {
            Some(d) => d.forward(lon, lat),
            None => Some((lon, lat)),
        }
    }

    /// The data's x/y (its CRS's unit) at a lon/lat (degrees).
    pub fn source_xy(&self, lon: f64, lat: f64) -> Option<(f64, f64)> {
        let (x, y) = self.source.forward(lon, lat)?;
        Some(match self.wrap_west {
            Some(west) => (west + (x - west).rem_euclid(360.0), y),
            None => (x, y),
        })
    }

    /// The data's x/y under a display x/y.
    pub fn display_to_source(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (lon, lat) = self.to_lon_lat(x, y)?;
        self.source_xy(lon, lat)
    }
}
