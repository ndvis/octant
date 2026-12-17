//! The display projections drawn on the GPU (`shaders/common/display.wgsl`)
//! and their CPU mirror, which the hover and table builders use so they agree
//! with what the shaders draw: Equal Earth on the WGS 84 ellipsoid (EPSG:8857),
//! Robinson and Mollweide spherical as PROJ defines them, Orthographic on the
//! sphere around a centre, all with the equatorial radius as 1 (display x/y
//! in Earth radii), ported from PROJ through proj4rs.
//! Each returns `None` off its world (the inverse refuses points outside the
//! outline, so a box's corners draw nothing).

use std::f64::consts::{FRAC_PI_2, PI, SQRT_2};

/// `display.wgsl`'s Interrupted Goode Homolosine (forward only, on the unit
/// sphere around `centre.x`): coastlines over data in Goode drawn in its own
/// CRS. Its CPU mirror is `octant_data::crs::igh::Igh`.
pub const GOODE_KIND: u32 = 5;

/// A display projection with a WGSL implementation, numbered as `display.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GpuDisplay {
    EqualEarth,
    Robinson,
    Mollweide,
    /// The hemisphere around `lon0`, `lat0` (degrees); the far side has no x/y.
    Orthographic {
        lon0: f64,
        lat0: f64,
    },
}

impl GpuDisplay {
    /// Its number in `display.wgsl` (0 is lon/lat).
    pub fn kind(self) -> u32 {
        match self {
            Self::EqualEarth => 1,
            Self::Robinson => 2,
            Self::Mollweide => 3,
            Self::Orthographic { .. } => 4,
        }
    }

    /// The centre the shaders take (`display_centre`, radians): the
    /// orthographic view's, else none.
    pub fn centre(self) -> [f32; 2] {
        match self {
            Self::Orthographic { lon0, lat0 } => {
                [lon0.to_radians() as f32, lat0.to_radians() as f32]
            }
            _ => [0.0; 2],
        }
    }

    /// Display x/y (Earth radii) of a lon/lat in degrees: within ±180° for
    /// the world maps, any (unwrapped past ±180°) for the globe.
    pub fn forward(self, lon: f64, lat: f64) -> Option<(f64, f64)> {
        let (lam, phi) = (lon.to_radians(), lat.to_radians());
        let lam_ok = match self {
            Self::Orthographic { .. } => lam.is_finite(),
            _ => lam.abs() <= PI + 1e-9,
        };
        if !(lam_ok && phi.abs() <= FRAC_PI_2 + 1e-9) {
            return None;
        }
        Some(match self {
            Self::EqualEarth => eqearth::forward(lam, phi),
            Self::Robinson => robin::forward(lam, phi),
            Self::Mollweide => moll::forward(lam, phi),
            Self::Orthographic { lon0, lat0 } => {
                ortho::forward(lam, phi, (lon0.to_radians(), lat0.to_radians()))?
            }
        })
    }

    /// The lon/lat in degrees of a display x/y; `None` off its world.
    pub fn inverse(self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (lam, phi) = match self {
            Self::EqualEarth => eqearth::inverse(x, y)?,
            Self::Robinson => robin::inverse(x, y)?,
            Self::Mollweide => moll::inverse(x, y)?,
            Self::Orthographic { lon0, lat0 } => {
                ortho::inverse(x, y, (lon0.to_radians(), lat0.to_radians()))?
            }
        };
        Some((lam.to_degrees(), phi.to_degrees()))
    }
}

#[path = "display_projection_ortho.rs"]
mod ortho;

/// Equal Earth (Šavrič, Patterson, Jenny 2018) on the WGS 84 ellipsoid:
/// through the authalic latitude, scaled by the authalic radius.
pub(crate) mod eqearth {
    const A1: f64 = 1.340264;
    const A2: f64 = -0.081106;
    const A3: f64 = 0.000893;
    const A4: f64 = 0.003796;
    /// y at the poles.
    const MAX_Y: f64 = 1.317_362_759_157_4;
    const ITERATIONS: usize = 12;
    /// WGS 84's first eccentricity, its square, and q at the pole (PROJ's `qsfn(1)`).
    pub(crate) const E: f64 = 0.081_819_190_842_621_49;
    pub(crate) const ES: f64 = 0.006_694_379_990_141_316_5;
    pub(crate) const QP: f64 = 1.995_531_087_502_837_6;
    /// The authalic radius over the equatorial one, `sqrt(QP / 2)`.
    pub(crate) const RQDA: f64 = 0.998_882_147_078_131_9;
    /// The authalic latitude back to the geographic one: `φ = β + Σ c_k sin 2kβ`.
    pub(crate) const C: [f64; 3] = [
        0.002_239_208_862_480_846_6,
        2.883_083_972_891_4e-6,
        5.033_182_663_690_439e-9,
    ];

    /// PROJ's `qsfn`: the authalic latitude is `asin(q(sin φ) / QP)`.
    pub(crate) fn q(s: f64) -> f64 {
        (1.0 - ES) * (s / (1.0 - ES * s * s) - ((1.0 - E * s) / (1.0 + E * s)).ln() / (2.0 * E))
    }

    fn m() -> f64 {
        3f64.sqrt() / 2.0
    }

    /// The denominator's polynomial and y's, at parametric latitude `t`.
    fn terms(t: f64) -> (f64, f64) {
        let (t2, t6) = (t * t, t.powi(6));
        let d = A1 + 3.0 * A2 * t2 + t6 * (7.0 * A3 + 9.0 * A4 * t2);
        (d, t * (A1 + A2 * t2 + t6 * (A3 + A4 * t2)))
    }

    pub fn forward(lam: f64, phi: f64) -> (f64, f64) {
        let sbeta = (q(phi.sin()) / QP).clamp(-1.0, 1.0);
        let t = (m() * sbeta).asin();
        let (d, y) = terms(t);
        (RQDA * lam * t.cos() / (m() * d), RQDA * y)
    }

    pub fn inverse(x: f64, y: f64) -> Option<(f64, f64)> {
        let (x, y) = (x / RQDA, y / RQDA);
        if y.abs() > MAX_Y {
            return None;
        }
        let mut t = y;
        for _ in 0..ITERATIONS {
            let (d, f) = terms(t);
            t -= (f - y) / d;
        }
        let lam = m() * x * terms(t).0 / t.cos();
        let s = t.sin() / m();
        if !(lam.abs() <= super::PI && s.abs() <= 1.0) {
            return None;
        }
        let beta = s.asin();
        let phi = beta
            + C[0] * (2.0 * beta).sin()
            + C[1] * (4.0 * beta).sin()
            + C[2] * (6.0 * beta).sin();
        Some((lam, phi))
    }
}

#[path = "display_projection_robin.rs"]
pub(crate) mod robin;

/// Mollweide, spherical.
mod moll {
    use super::{FRAC_PI_2, PI, SQRT_2};

    const ITERATIONS: usize = 10;
    /// Within this of a pole (radians) Newton starts from [`near_pole`]: from φ
    /// it converges too slowly there (10 steps leave 89.99° 4x too wide).
    const POLAR: f64 = 0.3;

    /// 2θ at `e` from the pole: `π − 2θ ≈ 2 (3π e² / 8)^⅓`, from
    /// `2θ + sin 2θ ≈ π − (4/3)(π/2 − θ)³` and `π sin φ ≈ π − π e² / 2`.
    fn near_pole(e: f64) -> f64 {
        PI - 2.0 * (3.0 * PI * e * e / 8.0).cbrt()
    }

    fn c_x() -> f64 {
        2.0 * SQRT_2 / PI
    }

    pub fn forward(lam: f64, phi: f64) -> (f64, f64) {
        // 2θ + sin 2θ = π sin φ, by Newton on 2θ; at the poles θ = ±π/2.
        let e = FRAC_PI_2 - phi.abs();
        let theta = if e <= 1e-9 {
            FRAC_PI_2.copysign(phi)
        } else {
            let k = PI * phi.sin();
            let mut a = if e < POLAR {
                near_pole(e).copysign(phi)
            } else {
                phi
            };
            for _ in 0..ITERATIONS {
                a -= (a + a.sin() - k) / (1.0 + a.cos());
            }
            a / 2.0
        };
        (c_x() * lam * theta.cos(), SQRT_2 * theta.sin())
    }

    pub fn inverse(x: f64, y: f64) -> Option<(f64, f64)> {
        let s = y / SQRT_2;
        if s.abs() > 1.0 {
            return None;
        }
        let theta = s.asin();
        let lam = x / (c_x() * theta.cos());
        let p = (2.0 * theta + (2.0 * theta).sin()) / PI;
        (lam.abs() <= PI && p.abs() <= 1.0).then(|| (lam, p.asin()))
    }
}
