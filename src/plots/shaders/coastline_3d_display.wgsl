// Coord mode 6 under the surface (`plot_kind` 0): coastlines placed in the
// surface's display as `surface_display.wgsl` places its cells: lon/lat
// (degrees) through `display.wgsl` `display_forward`, or, under
// `COAST_PLANE_KIND`, vertices already in the display's x/y (projected on the
// CPU, `app/reprojection/renderers.rs`); into `display_box` (left, top, right,
// bottom), heights read through the heatmap's table (over `lon_bounds` ×
// `lat_bounds` in radians, or over the box under `COAST_PLANE_KIND`).
const COAST_PLANE_KIND: u32 = 255u;
// A segment longer than this share of the box crosses a tear: not drawn.
const COAST_TORN: f32 = 0.25;

// The box point (fractions from its top left) of vertex `p`; `z` = 0 where it
// has none (the orthographic globe's far side).
fn coast_display_quad(p: vec2<f32>) -> vec3<f32> {
    let kind = coastline_uniforms.display_kind.x;
    var xy = vec3<f32>(p, 1.0);
    if (kind != COAST_PLANE_KIND) {
        xy = display_forward(kind, coastline_uniforms.display_centre.xy, radians(p));
    }
    let b = coastline_uniforms.display_box;
    return vec3<f32>((xy.x - b.x) / (b.z - b.x), (b.y - xy.y) / (b.y - b.w), xy.z);
}

// World position of box point `q` at `height` (`surface_display.wgsl` `display_world`).
fn coast_display_world(q: vec2<f32>, height: f32) -> vec3<f32> {
    let b = coastline_uniforms.display_box;
    let aspect = max(abs((b.z - b.x) / (b.y - b.w)), 0.1);
    return vec3<f32>(-aspect + q.x * 2.0 * aspect, height + 0.003, -1.0 + q.y * 2.0);
}

// The data's u/v under vertex `p` (box point `q`) through the heatmap's table;
// −1 off the table or the data.
fn coast_display_data_uv(p: vec2<f32>, q: vec2<f32>) -> vec2<f32> {
    let u = coastline_uniforms;
    var at = q;
    if (u.display_kind.x != COAST_PLANE_KIND) {
        let ll = radians(p);
        let turn = 6.2831853;
        let east = ll.x - u.lon_bounds.x;
        let lon = east - turn * floor(east / turn);
        at = vec2<f32>(
            lon / (u.lon_bounds.y - u.lon_bounds.x),
            (u.lat_bounds.y - ll.y) / (u.lat_bounds.y - u.lat_bounds.x),
        );
    }
    let on_table = all(at >= vec2<f32>(0.0)) && all(at <= vec2<f32>(1.0));
    let d = table_lookup(at, u.table_size);
    let on_data = all(d >= vec2<f32>(0.0)) && all(d <= vec2<f32>(1.0));
    return select(vec2<f32>(-1.0), d, on_table && on_data);
}

// The relief's height at data `d` (none off the data).
fn coast_display_height(d: vec2<f32>) -> f32 {
    let len = arrayLength(&data_buffer);
    if (any(d < vec2<f32>(0.0)) || len == 0u) {
        return 0.0;
    }
    let w = max(coastline_uniforms.width, 1u);
    let h = max(coastline_uniforms.height, 1u);
    let cell = min(vec2<u32>(d * vec2<f32>(f32(w), f32(h))), vec2<u32>(w - 1u, h - 1u));
    let height = surface_height(data_buffer[min(cell.y * w + cell.x, len - 1u)]);
    return select(height, max(0.0, height), coastline_uniforms.plot_mode == 2u);
}

fn display_coast_vertex(vertex_index: u32, instance_index: u32) -> VertexOutput {
    let base = (vertex_index / 2u) * 4u;
    if (base + 3u >= arrayLength(&coastline_verts)) {
        return invalid_vertex();
    }
    let p0 = vec2<f32>(coastline_verts[base], coastline_verts[base + 1u]);
    let p1 = vec2<f32>(coastline_verts[base + 2u], coastline_verts[base + 3u]);
    if (any(p0 != p0) || any(p1 != p1)) {
        return invalid_vertex();
    }
    let q0 = coast_display_quad(p0);
    let q1 = coast_display_quad(p1);
    if (q0.z < 0.5 || q1.z < 0.5 || any(abs(q1.xy - q0.xy) > vec2<f32>(COAST_TORN))) {
        return invalid_vertex();
    }
    let is_p1 = (vertex_index % 2u) == 1u;
    let p = select(p0, p1, is_p1);
    let q = select(q0.xy, q1.xy, is_p1);
    let d = coast_display_data_uv(p, q);
    let cam = coastline_uniforms.camera;
    let proj = camera_project(cam, camera_view(cam, coast_display_world(q, coast_display_height(d))));
    let other = coast_display_world(select(q1.xy, q0.xy, is_p1), 0.0);
    var out: VertexOutput;
    out.position = coast_widen(proj, other, instance_index);
    out.valid = 1.0;
    // The data's u/v, north first, as `fs_main` reads the slicer's (and crops).
    out.uv = vec2<f32>(d.x, select(1.0 - d.y, -1.0, d.y < 0.0));
    return out;
}
