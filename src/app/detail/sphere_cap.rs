//! The part of the unit sphere a 3D sphere's [`OrbitCamera`] shows, by
//! longitude and latitude, before any grid (`sphere_view.rs` maps it onto the
//! plotted grid; a reprojected sphere maps it through its CRS, `visible.rs`).

use std::f64::consts::{FRAC_PI_2, PI};

use crate::plots::camera::{DEFAULT_DISTANCE, FOV_SCALE, OrbitCamera};

/// The part of the unit sphere a camera shows (radians): the longitude under
/// its center, its latitudes, and how far in longitude it reaches from the
/// center along its poleward edge (every longitude around a pole) and its
/// equatorward edge (where cells look widest).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Cap {
    pub center_lon: f64,
    pub lat: (f64, f64),
    pub poleward: f64,
    pub equatorward: f64,
}

/// The cap `camera` shows; `None` at or beyond [`DEFAULT_DISTANCE`].
pub(super) fn visible_cap(camera: &OrbitCamera) -> Option<Cap> {
    if camera.distance >= DEFAULT_DISTANCE - 1e-4 {
        return None;
    }
    let eye = camera.eye();
    let r = (eye[0] * eye[0] + eye[1] * eye[1] + eye[2] * eye[2])
        .sqrt()
        .max(1e-6);
    let center_lon = f64::from(eye[0].atan2(eye[2]));
    let center_lat = f64::from((eye[1] / r).clamp(-1.0, 1.0).asin());

    let d = f64::from(camera.distance);
    let fov = f64::from(FOV_SCALE);
    let gamma_y = cap_angle(d, 1.0 / fov);
    let gamma_x = cap_angle(d, f64::from(camera.aspect) / fov);

    let lat_lo = (center_lat - gamma_y).max(-FRAC_PI_2);
    let lat_hi = (center_lat + gamma_y).min(FRAC_PI_2);
    let polar = lat_hi >= FRAC_PI_2 - 1e-6 || lat_lo <= -FRAC_PI_2 + 1e-6;
    let dlon_at = |lat: f64| (gamma_x / lat.cos().max(1e-6)).min(PI);
    let crosses_equator = lat_lo <= 0.0 && lat_hi >= 0.0;
    let equatorward = match crosses_equator {
        true => 0.0,
        false => lat_lo.abs().min(lat_hi.abs()),
    };
    let poleward = match polar {
        true => PI,
        false => dlon_at(lat_lo.abs().max(lat_hi.abs())),
    };
    Some(Cap {
        center_lon,
        lat: (lat_lo, lat_hi),
        poleward,
        equatorward: dlon_at(equatorward),
    })
}

/// Central angle on the unit sphere from the sub-camera point to the ray at
/// `tan_fov` from the view axis, clamped to the horizon when the ray misses
/// the globe.
fn cap_angle(d: f64, tan_fov: f64) -> f64 {
    let theta = tan_fov.atan();
    let d_sin = d * theta.sin();
    if d_sin < 1.0 {
        d_sin.asin() - theta
    } else {
        (1.0 / d.max(1.0)).acos()
    }
}
