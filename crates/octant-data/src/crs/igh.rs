//! Interrupted Goode Homolosine (`+proj=igh`), which `proj4rs` lacks: a port of
//! PROJ's `igh.cpp` (spherical, radius the ellipsoid's semi-major axis). Twelve
//! lobes, sinusoidal below 40°44'11.8" and Mollweide above, each centred on its
//! own meridian; points in the interruptions have no longitude/latitude.

use std::f64::consts::{FRAC_PI_2, PI, SQRT_2};

use super::resolve::proj4_param;

/// The latitude where the sinusoidal and Mollweide lobes meet.
const SEAM: f64 = (40.0 + 44.0 / 60.0 + 11.8 / 3600.0) * PI / 180.0;
/// Slack on the lobe edges (radians).
const EPSLN: f64 = 1e-10;
/// Mollweide constants (PROJ `moll`, `p = π/2`).
const MOLL_CX: f64 = 2.0 * SQRT_2 / PI;
const MOLL_CY: f64 = SQRT_2;
/// Mollweide lobes' vertical shift (`SEAM - moll_forward(0, SEAM).1`), so they
/// meet the sinusoidal lobes at `SEAM`.
const DY0: f64 = -0.052_803_527_368_412_76;
/// Unit-sphere |y| at the poles (`DY0 + MOLL_CY`).
const Y90: f64 = DY0 + MOLL_CY;
const WGS84_A: f64 = 6_378_137.0;

/// A `+proj=igh` grid: its sphere and false origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Igh {
    radius: f64,
    /// Central meridian, radians.
    lon_0: f64,
    x_0: f64,
    y_0: f64,
}

#[derive(Clone, Copy)]
enum Kind {
    Sinu,
    Moll,
}

/// One lobe: its projection, central meridian and false origin (radians).
#[derive(Clone, Copy)]
struct Lobe {
    kind: Kind,
    lam0: f64,
    y0: f64,
}

const fn deg(d: f64) -> f64 {
    d.to_radians()
}

/// Proj4 keys this port handles (PROJ's `igh` is spherical on `a`, so `b`/`rf`/`f`
/// have no effect; any scale, non-zero datum shift, prime meridian, or unit factor is rejected).
const SUPPORTED_KEYS: &[&str] = &[
    "proj", "lon_0", "x_0", "y_0", "R", "a", "b", "rf", "f", "ellps", "units", "datum", "towgs84",
    "no_defs", "type",
];

fn is_zero_towgs84(v: &str) -> bool {
    !v.is_empty()
        && v.split(',')
            .all(|c| c.parse::<f64>().is_ok_and(|n| n == 0.0))
}

impl Igh {
    /// The grid a proj string names, or `None` when it is not `+proj=igh` or has
    /// parameters this port does not read (another unit, scale, datum, or ellipsoid).
    pub fn from_proj4(proj4: &str) -> Option<Self> {
        let supported = proj4.split_whitespace().all(|tok| {
            tok.strip_prefix('+')
                .and_then(|rest| rest.split('=').next())
                .is_some_and(|key| SUPPORTED_KEYS.contains(&key))
        });
        let param = |key: &str| proj4_param(proj4, key);
        let number = |key: &str| param(key).map_or(Some(0.0), |v| v.parse::<f64>().ok());
        if !supported
            || param("proj") != Some("igh")
            || param("units").is_some_and(|u| u != "m")
            || param("datum").is_some_and(|d| d != "WGS84")
            || param("towgs84").is_some_and(|v| !is_zero_towgs84(v))
        {
            return None;
        }
        let radius = match (param("R"), param("a"), param("ellps")) {
            (Some(r), _, _) | (None, Some(r), _) => r.parse().ok()?,
            (None, None, None | Some("WGS84" | "GRS80")) => WGS84_A,
            (None, None, Some(_)) => return None,
        };
        let igh = Self {
            radius,
            lon_0: number("lon_0")?.to_radians(),
            x_0: number("x_0")?,
            y_0: number("y_0")?,
        };
        let valid = igh.radius > 0.0
            && [igh.radius, igh.lon_0, igh.x_0, igh.y_0]
                .into_iter()
                .all(f64::is_finite);
        valid.then_some(igh)
    }

    /// Its sphere's radius (metres), central meridian (radians) and false
    /// origin (metres): x/y in metres are `radius` times the unit sphere's,
    /// plus the origin (what `display.wgsl`'s Goode kind draws).
    pub fn frame(&self) -> (f64, f64, (f64, f64)) {
        let Self {
            radius,
            lon_0,
            x_0,
            y_0,
        } = *self;
        (radius, lon_0, (x_0, y_0))
    }

    /// Metres of a longitude/latitude in degrees.
    pub fn forward(&self, lon: f64, lat: f64) -> Option<(f64, f64)> {
        let (lam, phi) = (wrap(lon.to_radians() - self.lon_0), lat.to_radians());
        if !lam.is_finite() || !phi.is_finite() || phi.abs() > FRAC_PI_2 + EPSLN {
            return None;
        }
        let lobe = lobe(zone(lam, phi));
        let (x, y) = match lobe.kind {
            Kind::Sinu => sinu_forward(lam - lobe.lam0, phi),
            Kind::Moll => moll_forward(lam - lobe.lam0, phi),
        };
        let (x, y) = (x + lobe.lam0, y + lobe.y0);
        Some((x * self.radius + self.x_0, y * self.radius + self.y_0))
    }

    /// Longitude/latitude in degrees of metres; `None` in the interruptions and
    /// beyond the poles.
    pub fn inverse(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (x, y) = ((x - self.x_0) / self.radius, (y - self.y_0) / self.radius);
        if !x.is_finite() || !y.is_finite() || y.abs() > Y90 + EPSLN {
            return None;
        }
        let zone = zone(x, y);
        let lobe = lobe(zone);
        let (lam, phi) = match lobe.kind {
            Kind::Sinu => sinu_inverse(x - lobe.lam0, y - lobe.y0)?,
            Kind::Moll => moll_inverse(x - lobe.lam0, y - lobe.y0)?,
        };
        let lam = lam + lobe.lam0;
        in_lobe(zone, lam, phi).then(|| {
            let lon = wrap(lam + self.lon_0).to_degrees();
            (lon, phi.to_degrees())
        })
    }
}

/// Longitude in `[-π, π]`.
fn wrap(lam: f64) -> f64 {
    if lam.abs() <= PI {
        return lam;
    }
    lam - (2.0 * PI) * ((lam + PI) / (2.0 * PI)).floor()
}

/// PROJ's zones 1-12: 1-2 north Mollweide, 3-4 north sinusoidal, 5-8 south
/// sinusoidal, 9-12 south Mollweide.
const fn lobe(zone: u8) -> Lobe {
    let (kind, lam0, y0) = match zone {
        1 => (Kind::Moll, -100.0, DY0),
        2 => (Kind::Moll, 30.0, DY0),
        3 => (Kind::Sinu, -100.0, 0.0),
        4 => (Kind::Sinu, 30.0, 0.0),
        5 => (Kind::Sinu, -160.0, 0.0),
        6 => (Kind::Sinu, -60.0, 0.0),
        7 => (Kind::Sinu, 20.0, 0.0),
        8 => (Kind::Sinu, 140.0, 0.0),
        9 => (Kind::Moll, -160.0, -DY0),
        10 => (Kind::Moll, -60.0, -DY0),
        11 => (Kind::Moll, 20.0, -DY0),
        _ => (Kind::Moll, 140.0, -DY0),
    };
    Lobe {
        kind,
        lam0: deg(lam0),
        y0,
    }
}

/// The zone of `(lam, phi)`, or of `(x, y)` in radians on the unit sphere: the
/// seam sits at `y = SEAM` and the cuts at the same `x` as in longitude.
fn zone(h: f64, v: f64) -> u8 {
    let south = |base: u8| match h {
        h if h <= deg(-100.0) => base,
        h if h <= deg(-20.0) => base + 1,
        h if h <= deg(80.0) => base + 2,
        _ => base + 3,
    };
    match v {
        v if v >= SEAM => 1 + u8::from(h > deg(-40.0)),
        v if v >= 0.0 => 3 + u8::from(h > deg(-40.0)),
        v if v >= -SEAM => south(5),
        _ => south(9),
    }
}

/// Whether an inverse-projected point belongs to the lobe it was read from
/// (else it lies in an interruption). PROJ's limits, the polar extensions of
/// zones 1 and 2 included.
fn in_lobe(zone: u8, lam: f64, phi: f64) -> bool {
    let within = |lo: f64, hi: f64| lam >= deg(lo) - EPSLN && lam <= deg(hi) + EPSLN;
    let north_of = |lat: f64| phi >= deg(lat) - EPSLN && phi <= FRAC_PI_2 + EPSLN;
    match zone {
        1 => within(-180.0, -40.0) || (within(-40.0, -10.0) && north_of(60.0)),
        2 => {
            within(-40.0, 180.0)
                || (within(-180.0, -160.0) && north_of(50.0))
                || (within(-50.0, -40.0) && north_of(60.0))
        }
        3 => within(-180.0, -40.0),
        4 => within(-40.0, 180.0),
        5 | 9 => within(-180.0, -100.0),
        6 | 10 => within(-100.0, -20.0),
        7 | 11 => within(-20.0, 80.0),
        _ => within(80.0, 180.0),
    }
}

fn sinu_forward(lam: f64, phi: f64) -> (f64, f64) {
    (lam * phi.cos(), phi)
}

fn sinu_inverse(x: f64, y: f64) -> Option<(f64, f64)> {
    match y.abs() {
        a if a > FRAC_PI_2 + EPSLN => None,
        a if a >= FRAC_PI_2 - EPSLN => Some((0.0, y.clamp(-FRAC_PI_2, FRAC_PI_2))),
        _ => Some((x / y.cos(), y)),
    }
}

/// Mollweide on the unit sphere: Newton on `2θ + sin 2θ = π sin φ`.
fn moll_forward(lam: f64, phi: f64) -> (f64, f64) {
    if phi.abs() >= FRAC_PI_2 - EPSLN {
        return (0.0, MOLL_CY.copysign(phi));
    }
    let k = PI * phi.sin();
    let mut t = phi;
    let mut converged = false;
    for _ in 0..30 {
        let step = (t + t.sin() - k) / (1.0 + t.cos());
        t -= step;
        if step.abs() < 1e-12 {
            converged = true;
            break;
        }
    }
    // Near the poles the root is double and Newton crawls: there θ is ±π/2.
    let theta = if converged {
        0.5 * t
    } else {
        FRAC_PI_2.copysign(phi)
    };
    (MOLL_CX * lam * theta.cos(), MOLL_CY * theta.sin())
}

fn moll_inverse(x: f64, y: f64) -> Option<(f64, f64)> {
    let s = y / MOLL_CY;
    if s.abs() > 1.0 + EPSLN {
        return None;
    }
    let theta = s.clamp(-1.0, 1.0).asin();
    // At a pole every longitude is the same point.
    let cos = theta.cos();
    let lam = if cos < EPSLN {
        0.0
    } else {
        x / (MOLL_CX * cos)
    };
    if lam.abs() > PI + EPSLN {
        return None;
    }
    let s = ((2.0 * theta + (2.0 * theta).sin()) / PI).clamp(-1.0, 1.0);
    Some((lam, s.asin()))
}
