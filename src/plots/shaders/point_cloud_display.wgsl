// The point cloud in a display (`plans/PROJECTION_CHOICE_PLAN.md` phase 9):
// each point placed as the surface places its cells (`surface_display.wgsl`
// `display_quad`), from its cell centre's data u/v through the globe table
// (`common/globe.wgsl`, or the display's x/y under `PLANE_KIND`) into the
// display's box.

@group(0) @binding(2)
var<storage, read> coord_x_buffer: array<f32>;

@group(0) @binding(3)
var<storage, read> coord_y_buffer: array<f32>;

// Where the point of cell `cell` (x, y) of a `grid` sits in the box:
// fractions from its top left, `z` 0 where it has no point in the display.
fn point_box(cell: vec2<f32>, grid: vec2<f32>) -> vec3<f32> {
    let uv = (cell + 0.5) / grid;
    if (uniforms.display_kind.y == 0u) {
        return vec3<f32>(uv, 1.0);
    }
    return display_quad(uv);
}
