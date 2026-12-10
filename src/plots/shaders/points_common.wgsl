// Shared by the points draw (`points.wgsl`), cull (`points_cull.wgsl`) and pick
// (`points_pick.wgsl`) shaders: uniforms,
// per-batch buffers and where (and how large) one point lands on screen.

// Cells per side of the loaded-points density grid (`data/points.rs` `DENSITY_GRID_RES`).
const DENSITY_GRID_RES: u32 = 256u;

struct Uniforms {
    camera: Camera,
    slice: Slice,
    // xyz: (batch.origin - dataset_center) in world units; w: the batch's index (pick pass).
    batch_offset: vec4<f32>,
    // xyz: dataset extent (bbox_max - bbox_min) in world units; w: horizontal scale (2.0 / max(dx, dy)).
    extent_scale: vec4<f32>,
    // x: vertical_exaggeration, y: point_size (physical px), z: has_size_attr (0 or 1),
    // w: points kept per pixel where the data is denser (0 keeps all).
    render_params: vec4<f32>,
    // x: size_min_val, y: size_max_val, z: size_factor_min, w: size_factor_max.
    size_params: vec4<f32>,
    // xy: viewport width and height in physical px; zw: unused.
    viewport: vec4<f32>,
    color: ColorUniforms,
};

@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

@group(0) @binding(1)
var<storage, read> positions: array<f32>;

@group(0) @binding(2)
var<storage, read> values: array<f32>;

@group(0) @binding(3)
var<storage, read> sizes: array<f32>;

// Loaded points per cell over the dataset's x/y extent, row by row (y, then x).
@group(0) @binding(4)
var<storage, read> density: array<u32>;

fn attr_size_factor(pt_idx: u32) -> f32 {
    if (uniforms.render_params.z < 0.5) {
        return 1.0;
    }
    let idx = min(pt_idx, arrayLength(&sizes) - 1u);
    let sv = sizes[idx];
    let fmin = uniforms.size_params.z;
    let fmax = uniforms.size_params.w;
    if (sv != sv || abs(sv) > 1e30) {
        return fmin;
    }
    let denom = max(uniforms.size_params.y - uniforms.size_params.x, 1e-6);
    let t = clamp((sv - uniforms.size_params.x) / denom, 0.0, 1.0);
    return mix(fmin, fmax, t);
}

// Spacing of the loaded points around `norm_xy` (0..1 over the x/y extent): the cell's area
// over its count, so where finer levels arrive every point there shrinks to their spacing.
fn density_spacing(norm_xy: vec2<f32>) -> f32 {
    let res = f32(DENSITY_GRID_RES);
    let cell = vec2<u32>(clamp(norm_xy * res, vec2<f32>(0.0), vec2<f32>(res - 1.0)));
    let count = density[min(cell.y * DENSITY_GRID_RES + cell.x, arrayLength(&density) - 1u)];
    let area = uniforms.extent_scale.x * uniforms.extent_scale.y / (res * res);
    return sqrt(area / f32(max(count, 1u)));
}

// Smallest and largest splat a point draws as, in physical pixels.
const MIN_POINT_PX: f32 = 1.0;
const MAX_POINT_PX: f32 = 64.0;

// Point `pt_idx` relative to the dataset's centre, in world units.
fn point_rel(pt_idx: u32) -> vec3<f32> {
    let base = pt_idx * 3u;
    return vec3<f32>(
        positions[base] + uniforms.batch_offset.x,
        positions[base + 1u] + uniforms.batch_offset.y,
        positions[base + 2u] + uniforms.batch_offset.z,
    );
}

// Normalized [0, 1]^3 position, for the box slicer and the density grid.
fn point_norm(rel: vec3<f32>) -> vec3<f32> {
    return rel / max(uniforms.extent_scale.xyz, vec3<f32>(1e-6)) + vec3<f32>(0.5);
}

// Whether point `pt_idx` is drawn at all: the colour range, the NaN colour and the slice box
// may leave it out. Only the cull asks; the draw and the pick see the points it kept.
fn point_kept(pt_idx: u32) -> bool {
    let max_pts = min(arrayLength(&positions) / 3u, arrayLength(&values));
    if (pt_idx >= max_pts) {
        return false;
    }
    // Direct packed RGBA has no NaN or range to check, only its opacity.
    let raw_val = values[pt_idx];
    let bits = bitcast<u32>(raw_val);
    if (uniforms.color.colormap == COLORMAP_RGB_COMPOSITE) {
        if ((bits >> 24u) == 0u || !(uniforms.color.opacity > 0.0)) {
            return false;
        }
    } else {
        let is_nan_val = (bits & 0x7F800000u) == 0x7F800000u || raw_val != raw_val
            || abs(raw_val) > 1e30;
        if (is_nan_val && uniforms.color.use_nan_color == 0u) {
            return false;
        }
        if (!is_nan_val && uniforms.color.is_categorical == 0u) {
            if (uniforms.color.use_lowclip == 0u && raw_val < uniforms.color.cmin) {
                return false;
            }
            if (uniforms.color.use_highclip == 0u && raw_val > uniforms.color.cmax) {
                return false;
            }
        }
    }
    return slice_box_keeps(uniforms.slice, point_norm(point_rel(pt_idx)));
}

struct Placed {
    // False outside the near and far planes (or not a number).
    keep: bool,
    center_view: vec3<f32>,
    center_clip: vec4<f32>,
    // Half the splat's width, clamped, in view units and in pixels.
    half_view: f32,
    half_px: f32,
    // Pixels per view unit at the point's distance.
    px_per_view: f32,
};

// Where point `pt_idx` (in range: `point_kept`) is drawn, and how large.
fn place_point(pt_idx: u32) -> Placed {
    var p: Placed;
    p.keep = false;
    let rel = point_rel(pt_idx);
    // Scene space: X = East, Y = Elevation (Z), Z = -North (-Y).
    let h_scale = uniforms.extent_scale.w;
    let scene_pos = vec3<f32>(
        rel.x * h_scale,
        rel.z * h_scale * uniforms.render_params.x,
        -rel.y * h_scale,
    );
    p.center_view = camera_view(uniforms.camera, scene_pos);
    let dist = -p.center_view.z;
    if (!(dist > uniforms.camera.near) || !(dist < uniforms.camera.far)) {
        return p;
    }
    p.center_clip = camera_project(uniforms.camera, p.center_view);
    let px_per_view = camera_px_per_view(uniforms.camera, dist, uniforms.viewport.y);
    p.px_per_view = px_per_view;
    // Every point is `point_size` pixels, scaled only by the size attribute when one is set.
    let size_px = uniforms.render_params.y * attr_size_factor(pt_idx);
    p.half_px = 0.5 * clamp(size_px, MIN_POINT_PX, MAX_POINT_PX);
    p.half_view = p.half_px / px_per_view;
    p.keep = true;
    return p;
}
