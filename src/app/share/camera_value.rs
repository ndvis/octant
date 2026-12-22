//! A 3D plot's camera in a share link (`camera=`), as drawn.

use std::fmt::Write;

use super::build::round;
use crate::app::OctantApp;
use crate::plots::PlotType;

impl OctantApp {
    /// A 3D plot's camera as drawn, `pitch,yaw,distance[,tx,ty,tz]`
    /// (degrees, the yaw within [-180, 180); the target unless at the center,
    /// never for the sphere, which looks at its center and writes
    /// `,tilt,heading` instead when tilted or turned off north-up). Written
    /// for every 3D plot, the default view too: nothing else moves the
    /// receiver's camera back from where it was.
    pub(super) fn camera_value(&self, plot_type: PlotType) -> Option<String> {
        if !plot_type.is_3d() {
            return None;
        }
        let nav = &self.view.nav;
        // The sphere's tilted camera orbits its focus, so read the globe's own pose.
        let (rx, ry, distance, target, globe) = if plot_type == PlotType::Sphere {
            let dist = nav.orbit_distance(PlotType::Sphere);
            let globe = [
                round(nav.sphere_tilt.to_degrees(), 1),
                within_half_turn(nav.sphere_heading.to_degrees()),
            ];
            let globe = Some(globe).filter(|g| *g != [0.0; 2]);
            (
                nav.sphere_rotation_x,
                nav.sphere_rotation_y,
                dist,
                None,
                globe,
            )
        } else {
            let camera = nav.orbit_camera(plot_type, 1.0);
            // Rounded first, so a panning residue writes no `,0,0,0`.
            let target = Some(camera.target.map(|t| round(t, 2))).filter(|t| *t != [0.0; 3]);
            (
                camera.rotation_x,
                camera.rotation_y,
                camera.distance,
                target,
                None,
            )
        };
        let mut text = format!(
            "{},{},{}",
            round(rx.to_degrees(), 1),
            within_half_turn(ry.to_degrees()),
            // Three decimals: the sphere comes as close as 1.001 (~6 km).
            round(distance, 3)
        );
        for v in target.iter().flatten().chain(globe.iter().flatten()) {
            write!(text, ",{v}").ok();
        }
        Some(text)
    }
}

/// `degrees` to one decimal within [-180, 180): rounded first, so 179.96
/// wraps to -180, never 180.
fn within_half_turn(degrees: f32) -> f32 {
    let d = round(degrees, 1);
    round(d - 360.0 * ((d + 180.0) / 360.0).floor(), 1)
}
