// Coord mode 6 on the surface (reprojected, `plots/sphere_table.rs`): the
// coordinate buffers hold the globe table over the data's u/v
// (`common/mesh3d.wgsl` `globe_lon_lat`), placed through the display
// (`common/display.wgsl`, kind `display_kind.x`), or, under `PLANE_KIND`, a
// table of the display's x/y itself (a display only the CPU projects). The
// surface spans the display's box (`display_box`: left, top, right, bottom).
const PLANE_KIND: u32 = 255u;
// A cell wider or taller than this share of the box is torn (it straddles
// an interruption or the display's edge): culled.
const TORN_SPAN: f32 = 0.5;

// The display x/y under data `uv`, blended from the plane table's four nodes.
fn plane_xy(uv: vec2<f32>) -> vec2<f32> {
    let g = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)) * f32(GLOBE_NODES - 1u);
    let i = min(u32(g.x), GLOBE_NODES - 2u);
    let j = min(u32(g.y), GLOBE_NODES - 2u);
    let f = g - vec2<f32>(f32(i), f32(j));
    let top = mix(globe_node(i, j), globe_node(i + 1u, j), f.x);
    let bottom = mix(globe_node(i, j + 1u), globe_node(i + 1u, j + 1u), f.x);
    return mix(top, bottom, f.y);
}

// The point of the box (fractions from its top left) under data `uv`; `z` = 0
// where it has none (a gap of the data's CRS, the display's far side).
fn display_quad(uv: vec2<f32>) -> vec3<f32> {
    let kind = uniforms.display_kind.x;
    var xy: vec3<f32>;
    if (kind == PLANE_KIND) {
        xy = vec3<f32>(plane_xy(uv), 1.0);
    } else {
        let ll = globe_lon_lat(uv);
        xy = display_forward(kind, uniforms.display_centre.xy, ll);
        xy.z = select(xy.z, 0.0, abs(ll.y) > 2.0);
    }
    let b = uniforms.display_box;
    let q = vec2<f32>((xy.x - b.x) / (b.z - b.x), (b.y - xy.y) / (b.y - b.w));
    // Off-world nodes hold far-off values: a blend with one lands far outside.
    let near = all(q > vec2<f32>(-1.0)) && all(q < vec2<f32>(2.0));
    return vec3<f32>(q, select(0.0, xy.z, near));
}

// Half the world width of the reprojected surface: the box's aspect.
fn display_aspect() -> f32 {
    let b = uniforms.display_box;
    return max(abs((b.z - b.x) / (b.y - b.w)), 0.1);
}

// World x/z of box point `q`.
fn display_world(q: vec2<f32>) -> vec2<f32> {
    let aspect = display_aspect();
    return vec2<f32>(-aspect + q.x * 2.0 * aspect, -1.0 + q.y * 2.0);
}

// Whether cell (`cell_x`, `cell_y`) is not drawn: a corner without a point
// in the display, or torn across it.
fn display_culls(cell_x: u32, cell_y: u32, grid: vec2<f32>) -> bool {
    var lo = vec2<f32>(1e9);
    var hi = vec2<f32>(-1e9);
    for (var k = 0u; k < 4u; k++) {
        let corner = vec2<f32>(f32(k & 1u), f32(k >> 1u));
        let q = display_quad((vec2<f32>(f32(cell_x), f32(cell_y)) + corner) / grid);
        if (q.z < 0.5) {
            return true;
        }
        lo = min(lo, q.xy);
        hi = max(hi, q.xy);
    }
    return any(hi - lo > vec2<f32>(TORN_SPAN));
}
