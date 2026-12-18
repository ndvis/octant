//! The display projections drawn on the GPU (`shaders/common/display.wgsl`)
//! and their CPU mirror, which the hover and table builders use so they agree
//! with what the shaders draw: Equal Earth on the WGS 84 ellipsoid (EPSG:8857),
//! Robinson and Mollweide spherical as PROJ defines them, all with the
//! equatorial radius as 1 (display x/y in Earth radii), ported from PROJ
//! through proj4rs.
//! Each returns `None` off its world (the inverse refuses points outside the
//! outline, so a box's corners draw nothing).

use std::f64::consts::{FRAC_PI_2, PI, SQRT_2};

/// A display projection with a WGSL implementation, numbered as `display.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuDisplay {
    EqualEarth = 1,
    Robinson = 2,
    Mollweide = 3,
}

impl GpuDisplay {
    /// Its number in `display.wgsl` (0 is lon/lat).
    pub fn kind(self) -> u32 {
        self as u32
    }

    /// Display x/y (Earth radii) of a lon/lat in degrees.
    pub fn forward(self, lon: f64, lat: f64) -> Option<(f64, f64)> {
        let (lam, phi) = (lon.to_radians(), lat.to_radians());
        if !(lam.abs() <= PI + 1e-9 && phi.abs() <= FRAC_PI_2 + 1e-9) {
            return None;
        }
        Some(match self {
            Self::EqualEarth => eqearth::forward(lam, phi),
            Self::Robinson => robin::forward(lam, phi),
            Self::Mollweide => moll::forward(lam, phi),
        })
    }

    /// The lon/lat in degrees of a display x/y; `None` off its world.
    pub fn inverse(self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (lam, phi) = match self {
            Self::EqualEarth => eqearth::inverse(x, y)?,
            Self::Robinson => robin::inverse(x, y)?,
            Self::Mollweide => moll::inverse(x, y)?,
        };
        Some((lam.to_degrees(), phi.to_degrees()))
    }
}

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

/// Robinson, PROJ's table (5° nodes, single-precision cubic coefficients).
pub(crate) mod robin {
    /// `X[i]`, `Y[i]`: the cubic in degrees past node `i` (`5i`°).
    #[rustfmt::skip]
    pub(crate) const X: [[f32; 4]; 19] = [
        [1.0, 2.2199e-17, -7.15515e-05, 3.1103e-06],
        [0.9986, -0.000482243, -2.4897e-05, -1.3309e-06],
        [0.9954, -0.00083103, -4.48605e-05, -9.86701e-07],
        [0.99, -0.00135364, -5.9661e-05, 3.6777e-06],
        [0.9822, -0.00167442, -4.49547e-06, -5.72411e-06],
        [0.973, -0.00214868, -9.03571e-05, 1.8736e-08],
        [0.96, -0.00305085, -9.00761e-05, 1.64917e-06],
        [0.9427, -0.00382792, -6.53386e-05, -2.6154e-06],
        [0.9216, -0.00467746, -0.00010457, 4.81243e-06],
        [0.8962, -0.00536223, -3.23831e-05, -5.43432e-06],
        [0.8679, -0.00609363, -0.000113898, 3.32484e-06],
        [0.835, -0.00698325, -6.40253e-05, 9.34959e-07],
        [0.7986, -0.00755338, -5.00009e-05, 9.35324e-07],
        [0.7597, -0.00798324, -3.5971e-05, -2.27626e-06],
        [0.7186, -0.00851367, -7.01149e-05, -8.6303e-06],
        [0.6732, -0.00986209, -0.000199569, 1.91974e-05],
        [0.6213, -0.010418, 8.83923e-05, 6.24051e-06],
        [0.5722, -0.00906601, 0.000182, 6.24051e-06],
        [0.5322, -0.00677797, 0.000275608, 6.24051e-06],
    ];
    #[rustfmt::skip]
    pub(crate) const Y: [[f32; 4]; 19] = [
        [-5.20417e-18, 0.0124, 1.21431e-18, -8.45284e-11],
        [0.062, 0.0124, -1.26793e-09, 4.22642e-10],
        [0.124, 0.0124, 5.07171e-09, -1.60604e-09],
        [0.186, 0.0123999, -1.90189e-08, 6.00152e-09],
        [0.248, 0.0124002, 7.10039e-08, -2.24e-08],
        [0.31, 0.0123992, -2.64997e-07, 8.35986e-08],
        [0.372, 0.0124029, 9.88983e-07, -3.11994e-07],
        [0.434, 0.0123893, -3.69093e-06, -4.35621e-07],
        [0.4958, 0.0123198, -1.02252e-05, -3.45523e-07],
        [0.5571, 0.0121916, -1.54081e-05, -5.82288e-07],
        [0.6176, 0.0119938, -2.41424e-05, -5.25327e-07],
        [0.6769, 0.011713, -3.20223e-05, -5.16405e-07],
        [0.7346, 0.0113541, -3.97684e-05, -6.09052e-07],
        [0.7903, 0.0109107, -4.89042e-05, -1.04739e-06],
        [0.8435, 0.0103431, -6.4615e-05, -1.40374e-09],
        [0.8936, 0.00969686, -6.4636e-05, -8.547e-06],
        [0.9394, 0.00840947, -0.000192841, -4.2106e-06],
        [0.9761, 0.00616527, -0.000256, -4.2106e-06],
        [1.0, 0.00328947, -0.000319159, -4.2106e-06],
    ];
    const FXC: f64 = 0.8487;
    const FYC: f64 = 1.3523;
    const NODES: usize = 18;
    const ITERATIONS: usize = 8;

    fn v(c: [f32; 4], z: f64) -> f64 {
        let [a, b, c2, d] = c.map(f64::from);
        a + z * (b + z * (c2 + z * d))
    }

    fn dv(c: [f32; 4], z: f64) -> f64 {
        let [_, b, c2, d] = c.map(f64::from);
        b + 2.0 * z * c2 + 3.0 * z * z * d
    }

    fn row(table: &[[f32; 4]; 19], i: usize) -> [f32; 4] {
        table.get(i).copied().unwrap_or([0.0; 4])
    }

    pub fn forward(lam: f64, phi: f64) -> (f64, f64) {
        let deg = phi.abs().to_degrees();
        let i = ((deg / 5.0 + 1e-15).floor() as usize).min(NODES);
        let d = deg - 5.0 * i as f64;
        let y = v(row(&Y, i), d) * FYC;
        (v(row(&X, i), d) * FXC * lam, y.copysign(phi))
    }

    pub fn inverse(x: f64, y: f64) -> Option<(f64, f64)> {
        let target = (y / FYC).abs();
        if target > 1.0 {
            return None;
        }
        // The interval holding `target`, then Newton from a linear guess.
        let mut i = ((target * NODES as f64).floor() as usize).min(NODES - 1);
        while i > 0 && f64::from(row(&Y, i)[0]) > target {
            i -= 1;
        }
        while i < NODES - 1 && f64::from(row(&Y, i + 1)[0]) <= target {
            i += 1;
        }
        let (c, next) = (row(&Y, i), f64::from(row(&Y, i + 1)[0]));
        let mut t = 5.0 * (target - f64::from(c[0])) / (next - f64::from(c[0]));
        for _ in 0..ITERATIONS {
            t -= (v(c, t) - target) / dv(c, t);
        }
        let phi = (5.0 * i as f64 + t).to_radians().copysign(y);
        let lam = x / FXC / v(row(&X, i), t);
        (lam.abs() <= super::PI).then_some((lam, phi))
    }
}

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
