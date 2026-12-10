// Scattered 3D point cloud renderer: camera-facing squares, one instance per point the cull
// pass (`points_cull.wgsl`) kept, pulled from per-batch storage buffers.

// Indices of the points to draw, written by the cull pass.
@group(0) @binding(5)
var<storage, read> visible: array<u32>;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) val_bits: u32,
};

fn quad_corner(corner_idx: u32) -> vec2<f32> {
    switch corner_idx {
        case 0u: { return vec2<f32>(-1.0, -1.0); }
        case 1u: { return vec2<f32>( 1.0, -1.0); }
        case 2u: { return vec2<f32>( 1.0,  1.0); }
        case 3u: { return vec2<f32>(-1.0, -1.0); }
        case 4u: { return vec2<f32>( 1.0,  1.0); }
        default: { return vec2<f32>(-1.0,  1.0); }
    }
}

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_idx: u32,
    @builtin(instance_index) slot: u32,
) -> VertexOutput {
    var out: VertexOutput;
    out.val_bits = 0u;
    out.position = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    let pt_idx = visible[min(slot, arrayLength(&visible) - 1u)];
    let p = place_point(pt_idx);
    if (!p.keep) {
        return out;
    }
    out.val_bits = bitcast<u32>(values[pt_idx]);
    let corner = quad_corner(vertex_idx % 6u);
    out.position = camera_project(
        uniforms.camera,
        p.center_view + vec3<f32>(corner * p.half_view, 0.0),
    );
    return out;
}

fn shade(in: VertexOutput) -> vec4<f32> {
    if (uniforms.color.colormap == COLORMAP_RGB_COMPOSITE) {
        let bits = in.val_bits;
        let r = f32(bits & 0xFFu) / 255.0;
        let g = f32((bits >> 8u) & 0xFFu) / 255.0;
        let b = f32((bits >> 16u) & 0xFFu) / 255.0;
        let a = (f32((bits >> 24u) & 0xFFu) / 255.0) * uniforms.color.opacity;
        if (a <= 0.0) {
            discard;
        }
        return vec4<f32>(r, g, b, a);
    }
    let eval_color = evaluate_plot_color(bitcast<f32>(in.val_bits), uniforms.color);
    if (eval_color.a <= 0.0) {
        discard;
    }
    return eval_color;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return shade(in);
}

@fragment
fn fs_opaque(in: VertexOutput) -> @location(0) vec4<f32> {
    return oit_opaque(shade(in));
}

@fragment
fn fs_oit(in: VertexOutput) -> OitOutput {
    return oit_accumulate(shade(in), in.position.z, uniforms.camera);
}
