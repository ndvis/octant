//! A resolved CRS's transform to and from WGS 84 longitude/latitude in degrees:
//! through `proj4rs` (datum shift included), or our `igh`.

use proj4rs::proj::Proj;

use super::igh::Igh;
use super::resolve::WGS84_PROJ4;

/// Transforms between WGS 84 lon/lat (degrees) and a CRS's own x/y (its unit;
/// degrees when it is geographic).
#[derive(Clone)]
pub struct Projection(ProjectionKind);

#[derive(Clone)]
enum ProjectionKind {
    Proj4(Box<Pair>),
    Igh(Igh),
}

/// A CRS and WGS 84, both read by `proj4rs`.
#[derive(Clone)]
struct Pair {
    crs: Proj,
    wgs84: Proj,
}

impl Projection {
    /// Parses `proj4` into a transform, or returns `None` when it is unsupported.
    pub fn from_proj4(proj4: &str) -> Option<Self> {
        if let Some(igh) = Igh::from_proj4(proj4) {
            return Some(Self(ProjectionKind::Igh(igh)));
        }
        let crs = Proj::from_proj_string(proj4).ok()?;
        let wgs84 = Proj::from_proj_string(WGS84_PROJ4).ok()?;
        Some(Self(ProjectionKind::Proj4(Box::new(Pair { crs, wgs84 }))))
    }

    /// The CRS's x/y of a longitude/latitude in degrees; `None` outside its domain.
    /// Geographic CRSs return longitudes in `[-180, 180]` (callers with `0..360`
    /// source grids wrap to their extent's west edge).
    pub fn forward(&self, lon: f64, lat: f64) -> Option<(f64, f64)> {
        match &self.0 {
            ProjectionKind::Igh(igh) => igh.forward(lon, lat),
            ProjectionKind::Proj4(p) => {
                let (x, y) = run(&p.wgs84, &p.crs, lon.to_radians(), lat.to_radians())?;
                Some(match p.crs.is_latlong() {
                    true => (x.to_degrees(), y.to_degrees()),
                    false => (x, y),
                })
            }
        }
    }

    /// Longitude (in `[-180, 180]`) and latitude in degrees of the CRS's x/y.
    pub fn inverse(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        match &self.0 {
            ProjectionKind::Igh(igh) => igh.inverse(x, y),
            ProjectionKind::Proj4(p) => {
                let (x, y) = match p.crs.is_latlong() {
                    true => (x.to_radians(), y.to_radians()),
                    false => (x, y),
                };
                let (lon, lat) = run(&p.crs, &p.wgs84, x, y)?;
                let lon = match lon.to_degrees() {
                    lon if lon.abs() <= 180.0 => lon,
                    lon => (lon + 180.0).rem_euclid(360.0) - 180.0,
                };
                Some((lon, lat.to_degrees()))
            }
        }
    }
}

/// One point from `src` to `dst` (radians on the geographic side).
fn run(src: &Proj, dst: &Proj, x: f64, y: f64) -> Option<(f64, f64)> {
    let mut point = (x, y, 0.0);
    proj4rs::transform::transform(src, dst, &mut point).ok()?;
    (point.0.is_finite() && point.1.is_finite()).then_some((point.0, point.1))
}
