//! The part of the unit sphere a 3D sphere's [`OrbitCamera`] shows, by
//! longitude and latitude, before any grid (`sphere_view.rs` maps it onto the
//! plotted grid; a reprojected sphere maps it through its CRS, `visible.rs`).

use std::f64::consts::{FRAC_PI_2, PI};

use crate::plots::camera::{DEFAULT_DISTANCE, FOV_SCALE, OrbitCamera, intersect_unit_sphere};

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
    let eye = camera.eye();
    let r = (eye[0] * eye[0] + eye[1] * eye[1] + eye[2] * eye[2])
        .sqrt()
        .max(1e-6);
    if r >= DEFAULT_DISTANCE - 1e-4 {
        return None;
    }
    // When tilted, `camera.target` is the looked-at unit-sphere focus point;
    // when nadir, `camera.target` is the origin so the sub-camera point is `eye / r`.
    let t = camera.target;
    let t_len = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
    let tilted = t_len > 0.5;
    let focus = if tilted {
        [t[0] / t_len, t[1] / t_len, t[2] / t_len]
    } else {
        [eye[0] / r, eye[1] / r, eye[2] / r]
    };
    let center_lon = f64::from(focus[0].atan2(focus[2]));
    let center_lat = f64::from(focus[1].clamp(-1.0, 1.0).asin());

    let d = f64::from(r);
    let fov = f64::from(FOV_SCALE);
    let gamma_y = cap_angle(d, 1.0 / fov);
    let gamma_x = cap_angle(d, f64::from(camera.aspect) / fov);

    let (mut lat_lo, mut lat_hi) = (
        (center_lat - gamma_y).max(-FRAC_PI_2),
        (center_lat + gamma_y).min(FRAC_PI_2),
    );
    let max_dlon = match tilted {
        true => widen_for_tilt(camera, r, center_lon, (&mut lat_lo, &mut lat_hi)),
        false => 0.0,
    };
    let polar = lat_hi >= FRAC_PI_2 - 1e-6 || lat_lo <= -FRAC_PI_2 + 1e-6;
    let dlon_at = |lat: f64| (gamma_x / lat.cos().max(1e-6)).max(max_dlon).min(PI);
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

/// Rays per screen edge a tilted view samples: the latitude reached between
/// samples is what tiles would miss.
const EDGE_SAMPLES: u8 = 17;

/// Widens `lat` to what a tilted `camera` (eye `r` from the center) sees
/// along the screen's edges and limb, and to a pole on screen; returns the
/// farthest longitude from `center_lon` it reaches.
fn widen_for_tilt(camera: &OrbitCamera, r: f32, center_lon: f64, lat: (&mut f64, &mut f64)) -> f64 {
    let (lat_lo, lat_hi) = lat;
    let mut max_dlon = 0.0_f64;
    let step = 2.0 / f32::from(EDGE_SAMPLES - 1);
    for k in 0..EDGE_SAMPLES {
        let s = -1.0 + step * f32::from(k);
        for clip in [[s, -1.0], [s, 1.0], [-1.0, s], [1.0, s]] {
            let (o, dir) = camera.ray(clip);
            let Some(hit) = intersect_unit_sphere(o, dir).or_else(|| horizon_point(o, r, dir))
            else {
                continue;
            };
            let lat = f64::from(hit[1].clamp(-1.0, 1.0).asin());
            let lon = f64::from(hit[0].atan2(hit[2]));
            *lat_lo = lat_lo.min(lat);
            *lat_hi = lat_hi.max(lat);
            max_dlon = max_dlon.max(((lon - center_lon + PI).rem_euclid(2.0 * PI) - PI).abs());
        }
    }
    // A pole inside the screen is the one latitude extreme off its edges.
    let eye = camera.eye();
    for (sign, bound) in [(1.0_f32, lat_hi), (-1.0, lat_lo)] {
        let pole = [0.0, sign, 0.0];
        let faces_eye = sign * eye[1] > 1.0;
        let on_screen = camera
            .project(pole)
            .is_some_and(|c| c[0].abs() <= 1.0 && c[1].abs() <= 1.0);
        if faces_eye && on_screen {
            *bound = f64::from(sign) * FRAC_PI_2;
        }
    }
    max_dlon
}

/// Horizon tangent point on the unit sphere in the plane of `(eye, dir)` when
/// a tilted ray looks past the globe's limb into space.
fn horizon_point(eye: [f32; 3], r: f32, dir: [f32; 3]) -> Option<[f32; 3]> {
    if r <= 1.0 {
        return None;
    }
    let e = [eye[0] / r, eye[1] / r, eye[2] / r];
    let proj = dir[0] * e[0] + dir[1] * e[1] + dir[2] * e[2];
    let p = [
        dir[0] - e[0] * proj,
        dir[1] - e[1] * proj,
        dir[2] - e[2] * proj,
    ];
    let plen = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
    if plen < 1e-6 {
        return None;
    }
    let cos_a = 1.0 / r;
    let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt() / plen;
    Some([
        e[0] * cos_a + p[0] * sin_a,
        e[1] * cos_a + p[1] * sin_a,
        e[2] * cos_a + p[2] * sin_a,
    ])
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

#[cfg(test)]
mod tests {
    use super::super::sphere_view::visible_uv;
    use super::*;
    use crate::app::state::NavigationState;
    use crate::data::CoordinateGrid;
    use crate::plots::PlotType;

    #[test]
    fn a_tilted_view_with_the_pole_on_screen_reads_around_the_pole() {
        // The pole shows between the screen's edges: no edge ray reaches it.
        let nav = NavigationState {
            sphere_rotation_x: 0.9,
            sphere_rotation_y: 0.0,
            sphere_zoom: 1.6,
            sphere_tilt: 0.3,
            sphere_heading: 0.5,
            ..Default::default()
        };
        let cap = visible_cap(&nav.orbit_camera(PlotType::Sphere, 1.6)).expect("cap");
        assert_eq!((cap.lat.1, cap.poleward), (FRAC_PI_2, PI), "{cap:?}");
    }

    #[test]
    fn tilted_globe_centers_tile_window_on_focus_point() {
        let mut nav = NavigationState {
            sphere_rotation_x: 0.0,
            sphere_rotation_y: 0.0,
            sphere_zoom: 1.4,
            sphere_tilt: 0.9,
            ..Default::default()
        };
        let cam = nav.orbit_camera(PlotType::Sphere, 1.0);
        let win = visible_uv(&cam, &CoordinateGrid::GlobalRegular, (360, 180)).expect("visible");
        // Tilting toward the northern horizon covers the focus (u=0.5, v=0.5)
        // and expands northward (smaller v.0) compared to the nadir view.
        assert!(win.u.0 < 0.5 && win.u.1 > 0.5, "{:?}", win.u);
        assert!(win.v.0 < 0.5 && win.v.1 > 0.5, "{:?}", win.v);
        nav.sphere_tilt = 0.0;
        let nadir = nav.orbit_camera(PlotType::Sphere, 1.0);
        let nadir_win =
            visible_uv(&nadir, &CoordinateGrid::GlobalRegular, (360, 180)).expect("visible");
        assert!(win.v.0 < nadir_win.v.0, "tilted view reaches further north");
        assert_ne!(cam.eye(), nadir.eye());
    }
}
