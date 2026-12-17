// Bricked samples in a display (`reproject.wgsl`): a straight ray is no
// straight line through the bricks, so every step is taken and read through
// the table, its cell's brick looked up again when the cell changes (marked
// seen for the LOD feedback). Cells whose brick cannot show what `kind`
// asks still drop the sample when `skips`; no stride, no sub-blocks.

// The sample to take next from `i` in a display: `i`, or `i + 1` past a
// sample whose brick cannot draw.
fn display_sample(s: ptr<function, SampleBlocks>, i: i32, kind: u32, skips: bool) -> i32 {
    let l = display_logical((*s).p0 + (*s).dp * f32(i));
    let q = level0_of(l);
    (*s).q = q;
    (*s).off = off_data(l);
    if (!(*s).off) {
        let cell = sample_cell(q);
        if (any(cell != (*s).cell)) {
            enter_cell(s, i, cell);
            (*s).open = (*s).resident && block_open(brick_ranges[(*s).slot], kind, 0.0);
        }
    }
    // Each sample stands for its own step.
    (*s).stride = 1;
    (*s).i0 = i;
    (*s).end = i + 1;
    (*s).cell_end = i + 1;
    if (skips && ((*s).off || !(*s).open)) {
        return i + 1;
    }
    (*s).prev = (*s).at;
    (*s).at = i;
    return i;
}
