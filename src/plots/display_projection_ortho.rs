//! Orthographic on the unit sphere around a centre (`lam0`, `phi0`, radians),
//! as PROJ's `ortho.cpp` spherical case; `display.wgsl` kind 4 mirrors it.

use std::f64::consts::PI;

/// x/y of `lam`, `phi`; `None` on the far hemisphere (or for `NaN`).
pub fn forward(lam: f64, phi: f64, (lam0, phi0): (f64, f64)) -> Option<(f64, f64)> {
    let ((sd, cd), (sp, cp), (sp0, cp0)) = ((lam - lam0).sin_cos(), phi.sin_cos(), phi0.sin_cos());
    let cos_c = sp0 * sp + cp0 * cp * cd;
    if cos_c.is_nan() || cos_c < -1e-12 {
        return None;
    }
    Some((cp * sd, cp0 * sp - sp0 * cp * cd))
}

/// The lon/lat of `x`, `y` (longitude within ±π); `None` off the disc (or for
/// `NaN`). With c = asin ρ: sin c = ρ, so ρ cancels out of PROJ's formulas.
pub fn inverse(x: f64, y: f64, (lam0, phi0): (f64, f64)) -> Option<(f64, f64)> {
    let r2 = x * x + y * y;
    if r2.is_nan() || r2 > 1.0 + 2e-12 {
        return None;
    }
    if r2 < 1e-24 {
        return Some((lam0, phi0));
    }
    let cc = (1.0 - r2).max(0.0).sqrt();
    let (sp0, cp0) = phi0.sin_cos();
    let phi = (cc * sp0 + y * cp0).clamp(-1.0, 1.0).asin();
    let lam = lam0 + x.atan2(cp0 * cc - y * sp0);
    Some(((lam + PI).rem_euclid(2.0 * PI) - PI, phi))
}
