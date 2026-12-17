//! The mapping behind a reprojection (`plans/PROJECTION_CHOICE_PLAN.md`):
//! display x/y → lon/lat (the display's inverse) → the data's x/y (its CRS
//! forward). A display with a WGSL implementation (`plots::display_projection`)
//! runs its inverse on the GPU, the table then over lon/lat; any other is
//! composed into the table on the CPU (the fallback, phase 2).

use super::ReprojectionKey;
use crate::data::crs::lut::GeoBounds;
use crate::data::crs::projection::Projection;
use crate::plots::display_projection::GpuDisplay;

/// How far (display units, metres for most) a CPU display's x/y may land from
/// itself after its inverse and forward: farther, it is off the display's world
/// (the corners of the box around an ellipse).
const ROUND_TRIP: f64 = 1.0;
/// Points per side of a lon/lat box sampled for its box in the display.
const BOX_SAMPLES: usize = 64;

/// What a reprojection is drawn in.
#[derive(Clone)]
enum Display {
    LonLat,
    /// Projected by the shaders (`display.wgsl`), x/y in Earth radii.
    Gpu(GpuDisplay),
    /// Composed into the tables on the CPU.
    Cpu(Projection),
}

/// The data's CRS and the display's.
#[derive(Clone)]
pub struct Mapping {
    pub source: Projection,
    display: Display,
    /// The data's west edge when its CRS is lon/lat: its x is read within
    /// 360° east of it (data on 0..360 or past the antimeridian).
    wrap_west: Option<f64>,
    /// The data's CRS is the WGS 84 lon/lat the display's inverse yields, so
    /// its forward is skipped (a third of a preset table's projections).
    same_lon_lat: bool,
}

impl Mapping {
    /// `key`'s mapping; `None` when a proj string does not read.
    pub fn new(key: &ReprojectionKey) -> Option<Self> {
        Some(Self {
            source: Projection::from_proj4(&key.proj4)?,
            display: display_of(key.display.as_deref())?,
            wrap_west: key.geographic.then_some(key.edges.left),
            same_lon_lat: &*key.proj4 == super::display::WGS84_PROJ4,
        })
    }

    /// This mapping in another display (`ReprojectionKey::display`), the
    /// data's CRS kept rather than read again (every frame of a globe's turn).
    pub fn with_display(&self, display: Option<&str>) -> Option<Self> {
        let Self {
            source,
            display: _,
            wrap_west,
            same_lon_lat,
        } = self;
        Some(Self {
            source: source.clone(),
            display: display_of(display)?,
            wrap_west: *wrap_west,
            same_lon_lat: *same_lon_lat,
        })
    }

    /// Whether the display is lon/lat.
    pub fn lon_lat_display(&self) -> bool {
        matches!(self.display, Display::LonLat)
    }

    /// The display the shaders project, if they do.
    pub fn gpu(&self) -> Option<GpuDisplay> {
        match self.display {
            Display::Gpu(gpu) => Some(gpu),
            _ => None,
        }
    }

    /// Whether the tables are composed with the display on the CPU (else
    /// they are over lon/lat, the same for every display the GPU draws).
    pub fn composed(&self) -> bool {
        matches!(self.display, Display::Cpu(_))
    }

    /// The box in the display's x/y (`lon` holding x, `lat` y) around the
    /// lon/lat box `geo`, from a grid of its points: a whole-globe `geo` gives
    /// the display's world. `geo` itself under a lon/lat display.
    pub fn display_box(&self, geo: GeoBounds) -> Option<GeoBounds> {
        if self.lon_lat_display() {
            return Some(geo);
        }
        // The whole hemisphere, whatever the data covers: its centre is the
        // quad's, so turning the globe keeps the box (and the table) as it is.
        if let Some(GpuDisplay::Orthographic { .. }) = self.gpu() {
            let disc = [-1.0, 1.0];
            return Some(GeoBounds {
                lon: disc,
                lat: disc,
            });
        }
        let to_display = |lon, lat| self.display_xy(lon, lat);
        let (x, y) = crate::data::crs::lut::sampled_box(geo.lon, geo.lat, BOX_SAMPLES, to_display)?;
        (x[0] < x[1] && y[0] < y[1]).then_some(GeoBounds { lon: x, lat: y })
    }

    /// The lon/lat (degrees) of a display x/y; `None` off the display's world.
    pub fn to_lon_lat(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let d = match &self.display {
            Display::LonLat => return Some((x, y)),
            Display::Gpu(gpu) => return gpu.inverse(x, y),
            Display::Cpu(d) => d,
        };
        let (lon, lat) = d.inverse(x, y)?;
        let (bx, by) = d.forward(lon, lat)?;
        ((bx - x).hypot(by - y) <= ROUND_TRIP).then_some((lon, lat))
    }

    /// The display x/y of a lon/lat (degrees).
    pub fn display_xy(&self, lon: f64, lat: f64) -> Option<(f64, f64)> {
        match &self.display {
            Display::LonLat => Some((lon, lat)),
            Display::Gpu(gpu) => gpu.forward(lon, lat),
            Display::Cpu(d) => d.forward(lon, lat),
        }
    }

    /// The data's x/y (its CRS's unit) at a lon/lat (degrees).
    pub fn source_xy(&self, lon: f64, lat: f64) -> Option<(f64, f64)> {
        let (x, y) = match self.same_lon_lat {
            true => (lon, lat),
            false => self.source.forward(lon, lat)?,
        };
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

/// The display a key's proj string names; `None` when it does not read.
fn display_of(display: Option<&str>) -> Option<Display> {
    let Some(proj4) = display else {
        return Some(Display::LonLat);
    };
    Some(
        match gpu_display(proj4).or_else(|| super::ortho::gpu_display(proj4)) {
            Some(gpu) => Display::Gpu(gpu),
            None => Display::Cpu(Projection::from_proj4(proj4)?),
        },
    )
}

/// The GPU display a preset's proj string names.
fn gpu_display(proj4: &str) -> Option<GpuDisplay> {
    use super::DisplayProjection as D;
    match D::preset_of(proj4)? {
        D::EqualEarth => Some(GpuDisplay::EqualEarth),
        D::Robinson => Some(GpuDisplay::Robinson),
        D::Mollweide => Some(GpuDisplay::Mollweide),
        D::Native | D::LonLat | D::Orthographic | D::Custom(_) => None,
    }
}
