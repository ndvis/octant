// Display projections drawn on the GPU (`plots/display_projection.rs` is the
// CPU mirror the hover and table builders use; keep the two in step): 0
// lon/lat, 1 Equal Earth (WGS 84 ellipsoid, EPSG:8857), 2 Robinson and 3
// Mollweide (spherical, as PROJ), 4 Orthographic on the sphere around
// `centre` (lon, lat in radians; ignored by the others), 5 Interrupted Goode
// Homolosine on the unit sphere around `centre.x` (forward only: coastlines
// over data in Goode, mirrored by `octant_data::crs::igh`), with the
// equatorial radius as 1.
// Display x/y in Earth radii, lon/lat in radians. Results carry `z` = 1 where
// valid, 0 off the projection's world.

const DP_PI: f32 = 3.14159265;
const DP_HALF_PI: f32 = 1.57079633;
const DP_SQRT2: f32 = 1.41421356;
// Longitudes past ±π by f32 rounding still count (the world's east and west edges).
const DP_LAM_MAX: f32 = 3.1416;

const EQE_A1: f32 = 1.340264;
const EQE_A2: f32 = -0.081106;
const EQE_A3: f32 = 0.000893;
const EQE_A4: f32 = 0.003796;
const EQE_M: f32 = 0.86602540;
const EQE_MAX_Y: f32 = 1.31736276;
// WGS 84 (`display_projection.rs` `eqearth`): eccentricity, its square, q at
// the pole, the authalic radius ratio, and the authalic-to-geographic series.
const EQE_E: f32 = 0.0818191908;
const EQE_ES: f32 = 0.0066943800;
const EQE_QP: f32 = 1.9955310875;
const EQE_RQDA: f32 = 0.9988821471;
const EQE_C1: f32 = 0.0022392089;
const EQE_C2: f32 = 2.8830840e-6;
const EQE_C3: f32 = 5.0331827e-9;

const ROBIN_FXC: f32 = 0.8487;
const ROBIN_FYC: f32 = 1.3523;

var<private> ROBIN_X: array<vec4<f32>, 19> = array<vec4<f32>, 19>(
    vec4<f32>(1.0, 2.2199e-17, -7.15515e-05, 3.1103e-06),
    vec4<f32>(0.9986, -0.000482243, -2.4897e-05, -1.3309e-06),
    vec4<f32>(0.9954, -0.00083103, -4.48605e-05, -9.86701e-07),
    vec4<f32>(0.99, -0.00135364, -5.9661e-05, 3.6777e-06),
    vec4<f32>(0.9822, -0.00167442, -4.49547e-06, -5.72411e-06),
    vec4<f32>(0.973, -0.00214868, -9.03571e-05, 1.8736e-08),
    vec4<f32>(0.96, -0.00305085, -9.00761e-05, 1.64917e-06),
    vec4<f32>(0.9427, -0.00382792, -6.53386e-05, -2.6154e-06),
    vec4<f32>(0.9216, -0.00467746, -0.00010457, 4.81243e-06),
    vec4<f32>(0.8962, -0.00536223, -3.23831e-05, -5.43432e-06),
    vec4<f32>(0.8679, -0.00609363, -0.000113898, 3.32484e-06),
    vec4<f32>(0.835, -0.00698325, -6.40253e-05, 9.34959e-07),
    vec4<f32>(0.7986, -0.00755338, -5.00009e-05, 9.35324e-07),
    vec4<f32>(0.7597, -0.00798324, -3.5971e-05, -2.27626e-06),
    vec4<f32>(0.7186, -0.00851367, -7.01149e-05, -8.6303e-06),
    vec4<f32>(0.6732, -0.00986209, -0.000199569, 1.91974e-05),
    vec4<f32>(0.6213, -0.010418, 8.83923e-05, 6.24051e-06),
    vec4<f32>(0.5722, -0.00906601, 0.000182, 6.24051e-06),
    vec4<f32>(0.5322, -0.00677797, 0.000275608, 6.24051e-06),
);

var<private> ROBIN_Y: array<vec4<f32>, 19> = array<vec4<f32>, 19>(
    vec4<f32>(-5.20417e-18, 0.0124, 1.21431e-18, -8.45284e-11),
    vec4<f32>(0.062, 0.0124, -1.26793e-09, 4.22642e-10),
    vec4<f32>(0.124, 0.0124, 5.07171e-09, -1.60604e-09),
    vec4<f32>(0.186, 0.0123999, -1.90189e-08, 6.00152e-09),
    vec4<f32>(0.248, 0.0124002, 7.10039e-08, -2.24e-08),
    vec4<f32>(0.31, 0.0123992, -2.64997e-07, 8.35986e-08),
    vec4<f32>(0.372, 0.0124029, 9.88983e-07, -3.11994e-07),
    vec4<f32>(0.434, 0.0123893, -3.69093e-06, -4.35621e-07),
    vec4<f32>(0.4958, 0.0123198, -1.02252e-05, -3.45523e-07),
    vec4<f32>(0.5571, 0.0121916, -1.54081e-05, -5.82288e-07),
    vec4<f32>(0.6176, 0.0119938, -2.41424e-05, -5.25327e-07),
    vec4<f32>(0.6769, 0.011713, -3.20223e-05, -5.16405e-07),
    vec4<f32>(0.7346, 0.0113541, -3.97684e-05, -6.09052e-07),
    vec4<f32>(0.7903, 0.0109107, -4.89042e-05, -1.04739e-06),
    vec4<f32>(0.8435, 0.0103431, -6.4615e-05, -1.40374e-09),
    vec4<f32>(0.8936, 0.00969686, -6.4636e-05, -8.547e-06),
    vec4<f32>(0.9394, 0.00840947, -0.000192841, -4.2106e-06),
    vec4<f32>(0.9761, 0.00616527, -0.000256, -4.2106e-06),
    vec4<f32>(1.0, 0.00328947, -0.000319159, -4.2106e-06),
);

// Equal Earth's denominator polynomial and y at parametric latitude `t`.
fn eqe_terms(t: f32) -> vec2<f32> {
    let t2 = t * t;
    let t6 = t2 * t2 * t2;
    let d = EQE_A1 + 3.0 * EQE_A2 * t2 + t6 * (7.0 * EQE_A3 + 9.0 * EQE_A4 * t2);
    return vec2<f32>(d, t * (EQE_A1 + EQE_A2 * t2 + t6 * (EQE_A3 + EQE_A4 * t2)));
}

// PROJ's `qsfn`: the authalic latitude is asin(q(sin φ) / QP).
fn eqe_q(s: f32) -> f32 {
    return (1.0 - EQE_ES) * (s / (1.0 - EQE_ES * s * s) - log((1.0 - EQE_E * s) / (1.0 + EQE_E * s)) / (2.0 * EQE_E));
}

fn robin_v(c: vec4<f32>, z: f32) -> f32 {
    return c.x + z * (c.y + z * (c.z + z * c.w));
}

fn robin_dv(c: vec4<f32>, z: f32) -> f32 {
    return c.y + 2.0 * z * c.z + 3.0 * z * z * c.w;
}

// Display x/y of lon/lat `ll` (radians).
// Goode's lobes (PROJ `igh.cpp`): where the sinusoidal and Mollweide lobes
// meet, and the Mollweide lobes' shift that joins them there.
const IGH_SEAM: f32 = 0.71098799;
const IGH_DY0: f32 = -0.05280353;

// Mollweide's x/y on the unit sphere.
fn dp_moll(lam: f32, phi: f32) -> vec2<f32> {
    var theta = sign(phi) * DP_HALF_PI;
    if (abs(phi) < DP_HALF_PI - 1e-6) {
        let k = DP_PI * sin(phi);
        var a = phi;
        for (var n = 0; n < 10; n = n + 1) {
            a = a - (a + sin(a) - k) / (1.0 + cos(a));
        }
        theta = a * 0.5;
    }
    return vec2<f32>(2.0 * DP_SQRT2 / DP_PI * lam * cos(theta), DP_SQRT2 * sin(theta));
}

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

fn display_forward(kind: u32, centre: vec2<f32>, ll: vec2<f32>) -> vec3<f32> {
    let lam = ll.x;
    let phi = ll.y;
    if (kind == 5u) {
        let d = lam - centre.x;
        let wrapped = d - 2.0 * DP_PI * floor((d + DP_PI) / (2.0 * DP_PI));
        return vec3<f32>(dp_igh(wrapped, phi), 1.0);
    }
    if (kind == 4u) {
        let dl = lam - centre.x;
        let cos_c = sin(centre.y) * sin(phi) + cos(centre.y) * cos(phi) * cos(dl);
        let x = cos(phi) * sin(dl);
        let y = cos(centre.y) * sin(phi) - sin(centre.y) * cos(phi) * cos(dl);
        return vec3<f32>(x, y, select(0.0, 1.0, cos_c >= 0.0));
    }
    if (kind == 1u) {
        let sbeta = clamp(eqe_q(sin(phi)) / EQE_QP, -1.0, 1.0);
        let t = asin(EQE_M * sbeta);
        let k = eqe_terms(t);
        return vec3<f32>(EQE_RQDA * lam * cos(t) / (EQE_M * k.x), EQE_RQDA * k.y, 1.0);
    }
    if (kind == 2u) {
        let deg = degrees(abs(phi));
        let i = min(u32(floor(deg / 5.0)), 18u);
        let d = deg - 5.0 * f32(i);
        let y = robin_v(ROBIN_Y[i], d) * ROBIN_FYC;
        return vec3<f32>(robin_v(ROBIN_X[i], d) * ROBIN_FXC * lam, select(y, -y, phi < 0.0), 1.0);
    }
    if (kind == 3u) {
        return vec3<f32>(dp_moll(lam, phi), 1.0);
    }
    return vec3<f32>(degrees(lam), degrees(phi), 1.0);
}

// Lon/lat (radians) of display x/y `xy`; `z` = 0 off the projection's world.
fn display_inverse(kind: u32, centre: vec2<f32>, xy: vec2<f32>) -> vec3<f32> {
    let x = xy.x;
    let y = xy.y;
    if (kind == 4u) {
        let rho = length(xy);
        if (rho > 1.0) {
            return vec3<f32>(0.0);
        }
        if (rho < 1e-7) {
            return vec3<f32>(centre, 1.0);
        }
        let c = asin(rho);
        let phi = asin(clamp(cos(c) * sin(centre.y) + y * sin(c) * cos(centre.y) / rho, -1.0, 1.0));
        let lam = centre.x + atan2(x * sin(c), rho * cos(centre.y) * cos(c) - y * sin(centre.y) * sin(c));
        // Back within ±π, where the table's longitudes are.
        let wrapped = lam - 2.0 * DP_PI * floor((lam + DP_PI) / (2.0 * DP_PI));
        return vec3<f32>(wrapped, phi, 1.0);
    }
    if (kind == 1u) {
        let ey = y / EQE_RQDA;
        if (abs(ey) > EQE_MAX_Y) {
            return vec3<f32>(0.0);
        }
        var t = ey;
        for (var n = 0; n < 12; n = n + 1) {
            let k = eqe_terms(t);
            t = t - (k.y - ey) / k.x;
        }
        let lam = EQE_M * (x / EQE_RQDA) * eqe_terms(t).x / cos(t);
        let s = sin(t) / EQE_M;
        let ok = abs(lam) <= DP_LAM_MAX && abs(s) <= 1.0;
        let beta = asin(clamp(s, -1.0, 1.0));
        let phi = beta + EQE_C1 * sin(2.0 * beta) + EQE_C2 * sin(4.0 * beta) + EQE_C3 * sin(6.0 * beta);
        return vec3<f32>(lam, phi, select(0.0, 1.0, ok));
    }
    if (kind == 2u) {
        let goal = abs(y / ROBIN_FYC);
        if (goal > 1.0) {
            return vec3<f32>(0.0);
        }
        var i = min(u32(floor(goal * 18.0)), 17u);
        for (var n = 0; n < 2; n = n + 1) {
            if (i > 0u && ROBIN_Y[i].x > goal) {
                i = i - 1u;
            }
            if (i < 17u && ROBIN_Y[i + 1u].x <= goal) {
                i = i + 1u;
            }
        }
        let c = ROBIN_Y[i];
        var t = 5.0 * (goal - c.x) / (ROBIN_Y[i + 1u].x - c.x);
        for (var n = 0; n < 8; n = n + 1) {
            t = t - (robin_v(c, t) - goal) / robin_dv(c, t);
        }
        let phi = radians(5.0 * f32(i) + t);
        let lam = x / ROBIN_FXC / robin_v(ROBIN_X[i], t);
        return vec3<f32>(lam, select(phi, -phi, y < 0.0), select(0.0, 1.0, abs(lam) <= DP_LAM_MAX));
    }
    if (kind == 3u) {
        let s = y / DP_SQRT2;
        if (abs(s) > 1.0) {
            return vec3<f32>(0.0);
        }
        let theta = asin(s);
        let lam = x / (2.0 * DP_SQRT2 / DP_PI * cos(theta));
        let p = (2.0 * theta + sin(2.0 * theta)) / DP_PI;
        let ok = abs(lam) <= DP_LAM_MAX && abs(p) <= 1.0;
        return vec3<f32>(lam, asin(clamp(p, -1.0, 1.0)), select(0.0, 1.0, ok));
    }
    return vec3<f32>(radians(x), radians(y), 1.0);
}
