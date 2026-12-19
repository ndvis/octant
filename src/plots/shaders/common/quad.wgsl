// The data quad shared by `heatmap.wgsl` and `labels.wgsl`: its uniforms,
// vertex shader and cell lookup. Each shader binds group 0 binding 0 as
// `uniforms`, with these as its leading `quad` field (the heatmap's color
// parameters follow them), and includes `coords.wgsl`.

struct QuadUniforms {
    pan: vec2<f32>,
    zoom: f32,
    coord_mode: u32,
    aspect_scale: vec2<f32>,
    width: u32,
    height: u32,
    tile_bounds: vec4<f32>,
    lut_size_x: u32,
    lut_size_y: u32,
    // Coord mode 6 in a GPU display (`common/display.wgsl`, 0 for none): the
    // quad spans `display_box` (left, top, right, bottom, display x/y) and the
    // table `table_box` (west, north, east, south, degrees).
    display: u32,
    _pad1: u32,
    display_box: vec4<f32>,
    table_box: vec4<f32>,
    // The display's centre (`display.wgsl`, lon/lat radians in xy).
    display_centre: vec4<f32>,
    // The slicer's box over the whole data (`common/slice.wgsl`).
    slice: Slice,
};

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(model: VertexInput) -> VertexOutput {
    let q = uniforms.quad;
    // Quad vertices [-1..1] map to the tile's sub-region of the data space.
    let tile_u = mix(q.tile_bounds.x, q.tile_bounds.z, (model.position.x + 1.0) * 0.5);
    let tile_v = mix(q.tile_bounds.y, q.tile_bounds.w, (1.0 - model.position.y) * 0.5);
    let model_pos = vec2<f32>(tile_u * 2.0 - 1.0, 1.0 - tile_v * 2.0);
    var out: VertexOutput;
    out.position = vec4<f32>(model_pos * q.aspect_scale * q.zoom + q.pan, 0.0, 1.0);
    out.uv = model.uv;
    return out;
}

// Resolves a fragment's `uv` (over this quad, a tile's or the whole data's)
// into data-space sample uv (`table_uv(uv)` in coord mode 6, `uv` otherwise),
// or `vec2<f32>(-1.0)` when off the quad, cut away by the slicer's box, or off
// the reprojected data. Label outlines read their neighbours through it too,
// so they trace the cut's edge.
fn quad_sample_uv(uv: vec2<f32>) -> vec2<f32> {
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
        return vec2<f32>(-1.0);
    }
    let tb = uniforms.quad.tile_bounds;
    let data = mix(tb.xy, tb.zw, uv);
    if (!slice_box_keeps(uniforms.quad.slice, vec3<f32>(data, 0.5))) {
        return vec2<f32>(-1.0);
    }
    if (uniforms.quad.coord_mode == 6u) {
        let d = table_uv(uv);
        if (!on_data(d)) {
            return vec2<f32>(-1.0);
        }
        return d;
    }
    return uv;
}

// Index of the cell under `sample_uv` (already resolved by `quad_sample_uv`)
// in a buffer of `len` values: through the coordinate lookup tables in coord
// mode 2, else on an even grid.
fn quad_cell(sample_uv: vec2<f32>, len: u32) -> u32 {
    let q = uniforms.quad;
    let w = max(q.width, 1u);
    let h = max(q.height, 1u);
    var gx: u32;
    var gy: u32;
    if (q.coord_mode == 2u) {
        let max_lx = max(q.lut_size_x, 1u) - 1u;
        let max_ly = max(q.lut_size_y, 1u) - 1u;
        gx = min(u32(coord_x_buffer[clamp(u32(sample_uv.x * f32(max_lx) + 0.5), 0u, max_lx)]), w - 1u);
        gy = min(u32(coord_y_buffer[clamp(u32(sample_uv.y * f32(max_ly) + 0.5), 0u, max_ly)]), h - 1u);
    } else {
        gx = clamp(u32(sample_uv.x * f32(w)), 0u, w - 1u);
        gy = clamp(u32(sample_uv.y * f32(h)), 0u, h - 1u);
    }
    return min(gy * w + gx, min(w * h, len) - 1u);
}

// Whether a data uv from `table_uv` lies on the data.
fn on_data(d: vec2<f32>) -> bool {
    return all(d >= vec2<f32>(0.0)) && all(d <= vec2<f32>(1.0));
}

// Coord mode 6 (reprojected, `app/reprojection`): the coordinate buffers hold
// a table (`coords.wgsl` `table_lookup`), `lut_size_x` x `lut_size_y` nodes,
// over the quad itself, or in a GPU display over `table_box` in lon/lat, the
// quad's point taken there through the display's inverse. The data uv under
// `uv`; outside [0, 1] off the data.
fn table_uv(uv: vec2<f32>) -> vec2<f32> {
    let q = uniforms.quad;
    let size = vec2<u32>(q.lut_size_x, q.lut_size_y);
    if (q.display == 0u) {
        return table_lookup(uv, size);
    }
    let ll = display_inverse(q.display, q.display_centre.xy, mix(q.display_box.xy, q.display_box.zw, uv));
    let t = (degrees(ll.xy) - q.table_box.xy) / (q.table_box.zw - q.table_box.xy);
    if (ll.z < 0.5 || any(t < vec2<f32>(0.0)) || any(t > vec2<f32>(1.0))) {
        return vec2<f32>(-2.0);
    }
    return table_lookup(t, size);
}
