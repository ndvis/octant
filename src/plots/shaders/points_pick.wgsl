// Points pick pass: finds the front-most drawn point (one the cull kept) whose splat covers
// the cursor. Three dispatches per frame it runs, each one thread per kept point of a batch:
// `pick_depth` finds the nearest depth, `pick_batch` the lowest batch with a point there and
// `pick_point` that batch's lowest point there, so ties still name one point.

struct KeptArgs {
    vertex_count: u32,
    instance_count: u32,
    first_vertex: u32,
    first_instance: u32,
};

struct PickParams {
    // Cursor in physical pixels from the plot's top-left corner.
    cursor_px: vec2<f32>,
    // Smallest half width, in pixels, a point counts as under the cursor within.
    min_radius_px: f32,
    _pad: f32,
};

struct PickResult {
    depth: atomic<u32>,
    batch: atomic<u32>,
    point: atomic<u32>,
    _pad: u32,
};

@group(0) @binding(5)
var<storage, read> visible: array<u32>;

@group(0) @binding(6)
var<storage, read> kept: KeptArgs;

@group(0) @binding(7)
var<uniform> pick: PickParams;

@group(0) @binding(8)
var<storage, read_write> result: PickResult;

const PICK_WORKGROUP: u32 = 256u;
const NO_HIT: u32 = 0xffffffffu;

fn slot_of(gid: vec3<u32>, groups: vec3<u32>) -> u32 {
    return gid.y * groups.x * PICK_WORKGROUP + gid.x;
}

// This batch's index in the renderer (`points_draw.rs` writes it into `batch_offset.w`).
fn batch_index() -> u32 {
    return u32(uniforms.batch_offset.w);
}

// The depth bits of kept point `slot` (positive floats order as their bits) when its
// square splat covers the cursor; `NO_HIT` otherwise.
fn hit_depth(slot: u32) -> u32 {
    if (slot >= kept.instance_count || slot >= arrayLength(&visible)) {
        return NO_HIT;
    }
    let p = place_point(visible[slot]);
    if (!p.keep) {
        return NO_HIT;
    }
    let d = abs(clip_to_px(p.center_clip, uniforms.viewport.xy) - pick.cursor_px);
    // Written as `!(<=)` so a NaN position is never a hit.
    if (!(max(d.x, d.y) <= max(p.half_px, pick.min_radius_px))) {
        return NO_HIT;
    }
    return bitcast<u32>(-p.center_view.z);
}

@compute @workgroup_size(256)
fn pick_depth(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let d = hit_depth(slot_of(gid, groups));
    if (d != NO_HIT) {
        atomicMin(&result.depth, d);
    }
}

@compute @workgroup_size(256)
fn pick_batch(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let d = hit_depth(slot_of(gid, groups));
    if (d != NO_HIT && d == atomicLoad(&result.depth)) {
        atomicMin(&result.batch, batch_index());
    }
}

@compute @workgroup_size(256)
fn pick_point(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let slot = slot_of(gid, groups);
    let d = hit_depth(slot);
    if (d != NO_HIT && d == atomicLoad(&result.depth) && batch_index() == atomicLoad(&result.batch)) {
        atomicMin(&result.point, visible[slot]);
    }
}
