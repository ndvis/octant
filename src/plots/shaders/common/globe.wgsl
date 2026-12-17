// The globe table (`app/reprojection/globe.rs`), read by the sphere, the
// surface and the point cloud drawn in a display: `coord_x_buffer` and
// `coord_y_buffer` (declared by the shader including this) hold a
// GLOBE_NODES x GLOBE_NODES table over the data's u/v (the whole data, or a
// detail tile's window), rows from the north: per node its longitude (x
// buffer) and latitude (y buffer) in radians; a latitude past the poles
// (1000) where it has none.
const GLOBE_NODES: u32 = 257u;

fn globe_node(i: u32, j: u32) -> vec2<f32> {
    let k = j * GLOBE_NODES + i;
    return vec2<f32>(coord_x_buffer[k], coord_y_buffer[k]);
}

// `b`'s longitude taken to within half a turn of `a`'s, so blends never go
// the long way round the antimeridian.
fn near_lon(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    let d = b.x - a.x;
    return vec2<f32>(a.x + d - 6.2831853 * round(d / 6.2831853), b.y);
}

// The lon/lat under data `uv`, blended from the table's four nodes around it.
fn globe_lon_lat(uv: vec2<f32>) -> vec2<f32> {
    let g = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)) * f32(GLOBE_NODES - 1u);
    let i = min(u32(g.x), GLOBE_NODES - 2u);
    let j = min(u32(g.y), GLOBE_NODES - 2u);
    let f = g - vec2<f32>(f32(i), f32(j));
    let a = globe_node(i, j);
    let b = near_lon(a, globe_node(i + 1u, j));
    let c = near_lon(a, globe_node(i, j + 1u));
    let d = near_lon(a, globe_node(i + 1u, j + 1u));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}
