// The globe heightfield; `common/mesh3d.wgsl` holds what it shares with
// surface.wgsl. Modes: 0 smooth sphere, 1 bumpy terrain, 2 flat steps,
// 3 radial blocks.
const SCREEN_NORMAL_MODE: u32 = 1u;
const LIGHT_DIR = vec3<f32>(0.5, 0.7, 0.9);

// Radial displacement of `height_val`, a `height_buffer` value.
fn get_normalized_radial_dr(height_val: f32) -> f32 {
    let h = height_of(height_val);
    return h * 0.4 * uniforms.displacement_strength;
}

// Coord mode 6 (reprojected, `app/reprojection/globe.rs`): the coordinate
// buffers hold an n x n table over this mesh's cells' u/v (the whole data, or
// a detail tile's window), rows from the north: n first in the x buffer, then
// per node its longitude (x buffer) and latitude (y buffer) in radians; a
// latitude past the poles (1000) where it has none. Then in the y buffer one
// flag per cell, 1 where a corner has none: the nearest node is read.
fn globe_node(k: u32) -> vec2<f32> {
    return vec2<f32>(coord_x_buffer[k + 1u], coord_y_buffer[k]);
}

// A lon/lat as a unit vector, so blends work across the antimeridian and poles.
fn globe_unit(p: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(cos(p.y) * cos(p.x), cos(p.y) * sin(p.x), sin(p.y));
}

// The lon/lat under data `uv`, blended on the sphere from the table's four
// nodes around it.
fn globe_lon_lat(uv: vec2<f32>) -> vec2<f32> {
    let n = max(u32(coord_x_buffer[0]), 2u);
    let g = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)) * f32(n - 1u);
    let i = min(u32(g.x), n - 2u);
    let j = min(u32(g.y), n - 2u);
    let f = g - vec2<f32>(f32(i), f32(j));
    let k = j * n + i;
    if (coord_y_buffer[n * n + j * (n - 1u) + i] > 0.5) {
        return globe_node(k + select(0u, 1u, f.x >= 0.5) + select(0u, n, f.y >= 0.5));
    }
    let a = globe_unit(globe_node(k));
    let b = globe_unit(globe_node(k + 1u));
    let c = globe_unit(globe_node(k + n));
    let d = globe_unit(globe_node(k + n + 1u));
    let p = normalize(mix(mix(a, b, f.x), mix(c, d, f.x), f.y));
    return vec2<f32>(atan2(p.y, p.x), asin(clamp(p.z, -1.0, 1.0)));
}

// Coord mode 6: whether a corner of the cell has no lon/lat (it touches a gap).
fn off_globe(cell_x: u32, cell_y: u32, grid_w: u32, grid_h: u32) -> bool {
    let corners = array<vec2<f32>, 4>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 1.0),
    );
    for (var k = 0u; k < 4u; k++) {
        let at = sphere_lon_lat(cell_x, cell_y, corners[k], grid_w, grid_h);
        if (abs(at.y) > 2.0) {
            return true;
        }
    }
    return false;
}

fn is_subtile() -> bool {
    let tb = uniforms.tile_bounds;
    return tb.x > 0.0 || tb.y > 0.0 || tb.z < 1.0 || tb.w < 1.0;
}

fn sphere_lon_lat(
    cell_x: u32,
    cell_y: u32,
    model_xy: vec2<f32>,
    grid_w: u32,
    grid_h: u32,
) -> vec2<f32> {
    if (uniforms.coord_mode == 6u) {
        // The table spans this mesh's own cells (a detail tile has its own).
        let local_uv = (vec2<f32>(f32(cell_x), f32(cell_y)) + model_xy) / vec2<f32>(f32(grid_w), f32(grid_h));
        return globe_lon_lat(local_uv);
    }
    if (is_subtile()) {
        // Edge fractions of the tile, as `tile_bounds` and the coarse `slice_at`.
        let local_uv = (vec2<f32>(f32(cell_x), f32(cell_y)) + model_xy) / vec2<f32>(f32(grid_w), f32(grid_h));
        if (uniforms.coord_mode == 1u) {
            // A regional tile's `lon_bounds`/`lat_bounds` are its own edges
            // (`sphere_detail_draw`).
            let lon = mix(uniforms.lon_bounds.x, uniforms.lon_bounds.y, local_uv.x);
            let lat = clamp(mix(uniforms.lat_bounds.y, uniforms.lat_bounds.x, local_uv.y), -1.5707963, 1.5707963);
            return vec2<f32>(lon, lat);
        }
        let uv = mix(uniforms.tile_bounds.xy, uniforms.tile_bounds.zw, local_uv);
        let lon = (uv.x - 0.5) * 2.0 * 3.14159265;
        let lat = (0.5 - uv.y) * 3.14159265;
        return vec2<f32>(lon, lat);
    }
    return get_lon_lat(
        cell_x, cell_y, model_xy, grid_w, grid_h,
        uniforms.coord_mode, uniforms.lon_bounds, uniforms.lat_bounds,
    );
}

@vertex
fn vs_main(
    model: VertexInput,
    @builtin(instance_index) instance_idx: u32,
) -> VertexOutput {
    var out: VertexOutput;

    let grid_w = max(uniforms.width, 1u);
    let grid_h = max(uniforms.height, 1u);

    let cell_x = instance_idx % grid_w;
    let cell_y = instance_idx / grid_w;
    let max_idx = arrayLength(&data_buffer) - 1u;
    let safe_idx = min(instance_idx, max_idx);

    var raw_val = data_buffer[safe_idx];
    var height_val = height_value(safe_idx);
    if (uniforms.coord_mode == 6u && off_globe(cell_x, cell_y, grid_w, grid_h)) {
        out.position = vec4<f32>(0.0, 0.0, 0.0, 0.0);
        return out;
    }

    let coords = sphere_lon_lat(cell_x, cell_y, model.position.xy, grid_w, grid_h);
    var lon = coords.x;
    var lat = coords.y;
    let grid = vec2<f32>(f32(grid_w), f32(grid_h));
    let tb = uniforms.tile_bounds;
    var slice_xy = mix(tb.xy, tb.zw, (vec2<f32>(f32(cell_x), f32(cell_y)) + model.position.xy) / grid);
    if (uniforms.coord_mode == 4u || uniforms.coord_mode == 5u) {
        // HEALPix pixels have no rows: fractions of the globe.
        slice_xy = vec2<f32>(lon / 6.2831853 + 0.5, 0.5 - lat / 3.14159265);
    } else {
        // Fast per-instance vertex culling for coarse cells strictly inside
        // `hole_bounds` (depends only on `cell_x`/`cell_y`, never `model.position`,
        // so every vertex of an instance is culled or kept together).
        let hb = uniforms.hole_bounds;
        let cell_center = mix(tb.xy, tb.zw, (vec2<f32>(f32(cell_x), f32(cell_y)) + 0.5) / grid);
        let cell_pad = (tb.zw - tb.xy) * (1.5 / grid);
        if (hb.z > hb.x
            && cell_center.x - cell_pad.x >= hb.x && cell_center.x + cell_pad.x <= hb.z
            && cell_center.y - cell_pad.y >= hb.y && cell_center.y + cell_pad.y <= hb.w) {
            out.position = vec4<f32>(0.0, 0.0, 0.0, 0.0);
            return out;
        }
    }

    var pos_3d: vec3<f32>;
    var normal_3d: vec3<f32>;

    if (uniforms.mode == 0u) {
        // Mode 0: Smooth Sphere Projection (unit sphere)
        pos_3d = lon_lat_to_cartesian(1.0, lon, lat);
        normal_3d = normalize(pos_3d);
    } else if (uniforms.mode == 1u) {
        // Mode 1: Smooth Bumpy Terrain
        if (uniforms.coord_mode == 4u || uniforms.coord_mode == 5u) {
            let nside = healpix_nside(grid_w * grid_h);
            let healpix_uv = vec2<f32>(model.position.x, 1.0 - model.position.y);
            let nested = uniforms.coord_mode == 5u;
            raw_val = healpix_corner_mean(safe_idx, healpix_uv, nside, nested, false);
            height_val = healpix_corner_mean(safe_idx, healpix_uv, nside, nested, true);
        } else {
            let wrap_x = uniforms.coord_mode == 0u && !is_subtile();
            let sx = smooth_corner(cell_x, model.position.x, grid_w, wrap_x);
            let sy = smooth_corner(cell_y, model.position.y, grid_h, false);
            let corner_idx = min(sy.cell * grid_w + sx.cell, max_idx);
            raw_val = data_buffer[corner_idx];
            height_val = height_value(corner_idx);
            let corner = sphere_lon_lat(
                sx.at_cell, sy.at_cell, vec2<f32>(sx.frac, sy.frac), grid_w, grid_h,
            );
            lon = corner.x;
            lat = corner.y;
            slice_xy = mix(
                tb.xy,
                tb.zw,
                (vec2<f32>(f32(sx.at_cell), f32(sy.at_cell)) + vec2<f32>(sx.frac, sy.frac)) / grid,
            );
        }

        let dr = get_normalized_radial_dr(height_val);
        pos_3d = lon_lat_to_cartesian(1.0 + dr, lon, lat);
        normal_3d = normalize(pos_3d);
    } else if (uniforms.mode == 2u) {
        // Mode 2: Flat Steps
        let dr = get_normalized_radial_dr(height_val);
        let at_center = sphere_lon_lat(
            cell_x, cell_y, vec2<f32>(0.5, 0.5), grid_w, grid_h,
        );
        // Coord mode 6: a center in a gap has no lon/lat; light by the corner.
        let center_coords = select(at_center, vec2<f32>(lon, lat), abs(at_center.y) > 2.0);
        pos_3d = lon_lat_to_cartesian(1.0 + dr, lon, lat);
        normal_3d = normalize(lon_lat_to_cartesian(1.0, center_coords.x, center_coords.y));
    } else {
        // Mode 3: 3D Radial Lego Cubes
        let dr = get_normalized_radial_dr(height_val);
        var radius: f32;
        if (dr >= 0.0) {
            radius = mix(1.0, 1.0 + dr, model.position.z);
        } else {
            radius = mix(1.0 + dr, 1.0, model.position.z);
        }

        pos_3d = lon_lat_to_cartesian(radius, lon, lat);
        normal_3d = model.raw_normal;
    }

    // Coord mode 6: a smooth vertex at a neighbour's center in a gap has no lon/lat.
    if (uniforms.coord_mode == 6u && abs(lat) > 2.0) {
        out.position = vec4<f32>(0.0, 0.0, 0.0, 0.0);
        return out;
    }

    let pos_rot = camera_view(uniforms.camera, pos_3d);
    let norm_rot = camera_view_normal(uniforms.camera, normal_3d);

    out.position = camera_project(uniforms.camera, pos_rot);
    out.val = raw_val;
    out.rgb = unpack_composite_rgb(raw_val);
    // Radii back to normalized heights (`get_normalized_radial_dr`).
    let height_scale = 0.4 * uniforms.displacement_strength;
    let h = select(0.0, (length(pos_3d) - 1.0) / height_scale, height_scale > 0.0);
    out.slice_at = vec3<f32>(slice_xy, h);
    out.hole_at = slice_xy;
    if (uniforms.mode == 3u && uniforms.coord_mode != 4u && uniforms.coord_mode != 5u) {
        // Blocks are kept or cut whole, by their cell's center and value,
        // so none is left open.
        let center = mix(tb.xy, tb.zw, (vec2<f32>(f32(cell_x), f32(cell_y)) + 0.5) / grid);
        out.slice_at = vec3<f32>(center, select(0.0, get_normalized_radial_dr(height_val) / height_scale, height_scale > 0.0));
    }
    out.normal = norm_rot;
    out.world_pos = pos_rot;

    return out;
}

