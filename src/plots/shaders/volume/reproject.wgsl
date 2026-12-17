// A dense volume drawn in a display (`app/reprojection`, phase 8): the box's
// x and y are the display's box, each sample's data u/v read through the
// heatmap's table (`display_table`, per node the data's u, v and the cell
// flag of `coords.wgsl` `table_lookup`), over the box itself, or under a GPU
// display over `table_box` in lon/lat, reached through the display's inverse
// as `common/quad.wgsl` `table_uv` does. z stays the data's.

@group(0) @binding(10)
var display_table: texture_2d<f32>;

fn reprojected() -> bool {
    return uniforms.display_kind.y != 0u;
}

// The table's data u/v at fractions `t` of its box (`table_lookup` on a texture).
fn display_table_uv(t: vec2<f32>) -> vec2<f32> {
    let size = vec2<u32>(textureDimensions(display_table));
    let n = max(size, vec2<u32>(2u));
    let g = clamp(t, vec2<f32>(0.0), vec2<f32>(1.0)) * vec2<f32>(n - 1u);
    let i = min(vec2<u32>(g), n - 2u);
    let f = g - vec2<f32>(i);
    let a = textureLoad(display_table, i, 0);
    let b = textureLoad(display_table, i + vec2<u32>(1u, 0u), 0).xy;
    let c = textureLoad(display_table, i + vec2<u32>(0u, 1u), 0).xy;
    let d = textureLoad(display_table, i + vec2<u32>(1u, 1u), 0).xy;
    if (a.z > 0.5) {
        return select(select(a.xy, b, f.x >= 0.5), select(c, d, f.x >= 0.5), f.y >= 0.5);
    }
    return mix(mix(a.xy, b, f.x), mix(c, d, f.x), f.y);
}

// The data's u/v (v from the north) under box position `xy` (x right, y
// up); −1 off the data.
fn display_data_uv(xy: vec2<f32>) -> vec2<f32> {
    let uv = vec2<f32>(xy.x, 1.0 - xy.y);
    var t = uv;
    let kind = uniforms.display_kind.x;
    if (kind != 0u) {
        let b = uniforms.display_box;
        let ll = display_inverse(kind, uniforms.display_centre.xy, mix(b.xy, b.zw, uv));
        let tb = uniforms.table_box;
        t = select((degrees(ll.xy) - tb.xy) / (tb.zw - tb.xy), vec2<f32>(-1.0), ll.z < 0.5);
    }
    if (any(t < vec2<f32>(0.0)) || any(t > vec2<f32>(1.0))) {
        return vec2<f32>(-1.0);
    }
    let d = display_table_uv(t);
    return select(vec2<f32>(-1.0), d, all(d >= vec2<f32>(0.0)) && all(d <= vec2<f32>(1.0)));
}

// `logical_coord` of `p` through the display: x negative off the data.
fn dense_logical(p: vec3<f32>) -> vec3<f32> {
    if (!reprojected()) {
        return logical_coord(p);
    }
    return vec3<f32>(display_data_uv(p.xy), 1.0 - p.z);
}

// Whether logical coordinates from `dense_logical` lie off the data.
fn off_data(l: vec3<f32>) -> bool {
    return l.x < 0.0;
}

// Whether `p` has data under it (always, drawn in the data's own box).
fn in_display(p: vec3<f32>) -> bool {
    return !reprojected() || display_data_uv(p.xy).x >= 0.0;
}
