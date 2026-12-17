// The bricked walk in a display (`reproject.wgsl`), as `walk.wgsl` steps a
// dense one: a straight ray is no straight line through the voxels, so the
// walk takes the ray's fixed steps, each step's voxel read through the
// table from the brick resident at its cell (marked seen for the LOD
// feedback), `walk_off` where it has no data.

fn walk_begin_display(ray: Ray) -> Walk {
    var w: Walk;
    w.step = ray.step;
    w.count = ray.count;
    w.i = 0;
    w.cell = vec3<i32>(-1);
    w.cell_exit = WALK_NEVER;
    walk_place(&w, ray.entry + 0.5 * ray.step);
    w.axis = -1;
    return w;
}

// The walk at unit-box position `p`: its voxel through the table.
fn walk_place(w: ptr<function, Walk>, p: vec3<f32>) {
    (*w).pos = p;
    let l = display_logical(p);
    (*w).off = off_data(l);
    let q = level0_of(l);
    let cell = sample_cell(q);
    if (!(*w).off && any(cell != (*w).cell)) {
        (*w).cell = cell;
        mark_seen(cell);
        (*w).entry = textureLoad(brick_table, cell, 0);
    }
    (*w).texel = vec3<i32>(floor(atlas_position(q).xyz));
    let t = f32((*w).i) / f32(max((*w).count, 1));
    (*w).t = t;
    (*w).t_max = vec3<f32>(t + 1.0 / f32(max((*w).count, 1)));
}

fn walk_step_display(w: ptr<function, Walk>) -> bool {
    (*w).i += 1;
    (*w).axis = 3;
    if ((*w).i >= (*w).count) {
        return false;
    }
    walk_place(w, (*w).pos + (*w).step);
    return true;
}

// Whether the walk's current voxel lies off the data (in a display only).
fn walk_off(w: Walk) -> bool {
    return reprojected() && w.off;
}
