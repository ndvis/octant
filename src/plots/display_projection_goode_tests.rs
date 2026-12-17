//! `display.wgsl`'s Goode kind (`goode.wgsl`) against the data crate's `igh`,
//! the CPU projection of data in Goode.

use crate::data::crs::igh::Igh;

/// Forward over a grid crossing every lobe, the seams and the poles, for two
/// central meridians, as `Igh` on the unit sphere computes it (f32 on the GPU).
/// Skipped without a GPU.
#[test]
fn the_shader_draws_goode_as_the_data_crate_does() {
    let Some((device, queue)) = super::test_gpu::device() else {
        eprintln!("SKIPPED the_shader_draws_goode_as_the_data_crate_does: no GPU device");
        return;
    };
    for lon_0 in [0.0_f64, 150.0] {
        let Some(igh) = Igh::from_proj4(&format!("+proj=igh +R=1 +lon_0={lon_0}")) else {
            panic!("igh with lon_0={lon_0} did not read");
        };
        // Plus both edges of the antimeridian, where the coastlines are split.
        let points: Vec<(f64, f64)> = (0..37)
            .flat_map(|i| {
                (0..19).map(move |j| (-179.5 + 9.97 * f64::from(i), -90.0 + 10.0 * f64::from(j)))
            })
            .chain(
                [-180.0, 180.0]
                    .into_iter()
                    .flat_map(|lon| [(lon, 0.0), (lon, 50.0), (lon, -50.0)]),
            )
            .collect();
        let input: Vec<f32> = points
            .iter()
            .flat_map(|&(lon, lat)| [lon.to_radians() as f32, lat.to_radians() as f32, 0.0, 0.0])
            .collect();
        let centre = [lon_0.to_radians() as f32, 0.0];
        let kind = super::display_projection::GOODE_KIND;
        let out = super::display_projection_gpu::run(&device, &queue, kind, centre, &input);
        for (o, &(lon, lat)) in out.chunks(7).zip(&points) {
            let (x, y) = igh.forward(lon, lat).unwrap_or((f64::NAN, f64::NAN));
            let near = |a: f32, b: f64| (f64::from(a) - b).abs() < 2e-4;
            assert!(
                o[2] == 1.0 && near(o[0], x) && near(o[1], y) && near(o[6], std::f64::consts::PI),
                "lon_0 {lon_0} at {lon},{lat}: {o:?} vs {x},{y}"
            );
        }
    }
}
