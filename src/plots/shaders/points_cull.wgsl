// Points cull pass: one thread per point of a batch; appends the points that land on screen
// to `visible_out` and counts them into the batch's indirect draw (`points.wgsl` draws them).

struct DrawArgs {
    vertex_count: u32,
    instance_count: atomic<u32>,
    first_vertex: u32,
    first_instance: u32,
};

@group(0) @binding(5)
var<storage, read_write> visible_out: array<u32>;

@group(0) @binding(6)
var<storage, read_write> draw_args: DrawArgs;

const CULL_WORKGROUP: u32 = 256u;

// Stable value in [0, 1) per point (PCG hash), so the share kept does not flicker.
fn hash01(i: u32) -> f32 {
    let state = i * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return f32((word >> 22u) ^ word) / 4294967296.0;
}

@compute @workgroup_size(256)
fn cs_main(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let pt_idx = gid.y * groups.x * CULL_WORKGROUP + gid.x;
    if (!point_kept(pt_idx)) {
        return;
    }
    let p = place_point(pt_idx);
    if (!p.keep) {
        return;
    }
    // Off screen, the splat's half width included.
    let ndc = p.center_clip.xy / p.center_clip.w;
    let pad = 2.0 * p.half_px / max(uniforms.viewport.xy, vec2<f32>(1.0));
    // Written as `!all(<=)` so a NaN position is culled too.
    if (!all(abs(ndc) <= vec2<f32>(1.0) + pad)) {
        return;
    }
    // Where more than `per_px` points share a pixel, the rest are hidden behind them:
    // keep a stable random share of that many. A flat cloud (no x or y extent) has no
    // density cell area to thin by, so it keeps all.
    let per_px = uniforms.render_params.w;
    let ext = uniforms.extent_scale.xy;
    if (per_px > 0.0 && min(ext.x, ext.y) >= 1e-3 * max(ext.x, ext.y)) {
        let rel = point_rel(pt_idx);
        let spacing_px = density_spacing(point_norm(rel).xy) * uniforms.extent_scale.w
            * p.px_per_view;
        if (hash01(pt_idx) >= per_px * spacing_px * spacing_px) {
            return;
        }
    }
    let slot = atomicAdd(&draw_args.instance_count, 1u);
    if (slot < arrayLength(&visible_out)) {
        visible_out[slot] = pt_idx;
    }
}
