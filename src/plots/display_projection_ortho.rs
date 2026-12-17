//! Orthographic on the unit sphere around a centre (`lam0`, `phi0`, radians),
//! as PROJ's `ortho.cpp` spherical case; `display.wgsl` kind 4 mirrors it.

use std::f64::consts::PI;

/// x/y of `lam`, `phi`; `None` on the far hemisphere.
pub fn forward(lam: f64, phi: f64, (lam0, phi0): (f64, f64)) -> Option<(f64, f64)> {
    let (dl, (sp, cp), (sp0, cp0)) = (lam - lam0, phi.sin_cos(), phi0.sin_cos());
    let cos_c = sp0 * sp + cp0 * cp * dl.cos();
    if cos_c < -1e-12 {
        return None;
    }
    Some((cp * dl.sin(), cp0 * sp - sp0 * cp * dl.cos()))
}

/// The lon/lat of `x`, `y` (longitude within ±π); `None` off the disc.
pub fn inverse(x: f64, y: f64, (lam0, phi0): (f64, f64)) -> Option<(f64, f64)> {
    let rho = x.hypot(y);
    if rho > 1.0 + 1e-12 {
        return None;
    }
    if rho < 1e-12 {
        return Some((lam0, phi0));
    }
    let (sc, cc) = rho.min(1.0).asin().sin_cos();
    let (sp0, cp0) = phi0.sin_cos();
    let phi = (cc * sp0 + y * sc * cp0 / rho).clamp(-1.0, 1.0).asin();
    let lam = lam0 + (x * sc).atan2(rho * cp0 * cc - y * sp0 * sc);
    Some(((lam + PI).rem_euclid(2.0 * PI) - PI, phi))
}
