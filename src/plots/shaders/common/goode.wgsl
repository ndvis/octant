// Interrupted Goode Homolosine (`display.wgsl` kind 5), forward only, on the
// unit sphere; mirrored by `octant_data::crs::igh`. Included after
// `display.wgsl`, whose `dp_moll` the Mollweide lobes use.

// Goode's lobes (PROJ `igh.cpp`): where the sinusoidal and Mollweide lobes
// meet, and the Mollweide lobes' shift that joins them there.
const IGH_SEAM: f32 = 0.71098799;
const IGH_DY0: f32 = -0.05280353;

// Goode's x/y of `lam` (east of its central meridian, within ±π), `phi`.
fn dp_igh(lam: f32, phi: f32) -> vec2<f32> {
    var lam0 = radians(-100.0);
    if (phi >= 0.0) {
        lam0 = select(radians(-100.0), radians(30.0), lam > radians(-40.0));
    } else if (lam > radians(80.0)) {
        lam0 = radians(140.0);
    } else if (lam > radians(-20.0)) {
        lam0 = radians(20.0);
    } else if (lam > radians(-100.0)) {
        lam0 = radians(-60.0);
    } else {
        lam0 = radians(-160.0);
    }
    if (abs(phi) < IGH_SEAM) {
        return vec2<f32>((lam - lam0) * cos(phi) + lam0, phi);
    }
    let m = dp_moll(lam - lam0, phi);
    return vec2<f32>(m.x + lam0, m.y + sign(phi) * IGH_DY0);
}

// Goode's x/y of lon/lat `ll` (radians) around central meridian `lon0`.
fn goode_forward(lon0: f32, ll: vec2<f32>) -> vec2<f32> {
    // Wrapped only past ±π, so +180° keeps its east side.
    var d = ll.x - lon0;
    if (abs(d) > DP_PI) {
        d = d - 2.0 * DP_PI * floor((d + DP_PI) / (2.0 * DP_PI));
    }
    return dp_igh(d, ll.y);
}
