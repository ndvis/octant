//! Reusable unit cube and quad geometry generators for instanced GPU rendering.

/// Reusable unit cube mesh generator (24 vertices, 36 indices) for instanced 3D rendering.
pub fn build_unit_cube_mesh<V, F>(mut make_vertex: F) -> (Vec<V>, Vec<u32>)
where
    F: FnMut([f32; 3], [f32; 3]) -> V,
{
    let faces: [([[f32; 3]; 4], [f32; 3]); 6] = [
        (
            [
                [0.0, 0.0, 1.0],
                [0.0, 1.0, 1.0],
                [1.0, 0.0, 1.0],
                [1.0, 1.0, 1.0],
            ],
            [0.0, 1.0, 0.0],
        ),
        (
            [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
            ],
            [0.0, -1.0, 0.0],
        ),
        (
            [
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
            ],
            [0.0, 0.0, -1.0],
        ),
        (
            [
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
            ],
            [0.0, 0.0, 1.0],
        ),
        (
            [
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0, 1.0, 1.0],
            ],
            [-1.0, 0.0, 0.0],
        ),
        (
            [
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [1.0, 1.0, 0.0],
                [1.0, 1.0, 1.0],
            ],
            [1.0, 0.0, 0.0],
        ),
    ];
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (pts, norm) in faces {
        let base = vertices.len() as u32;
        vertices.push(make_vertex(pts[0], norm));
        vertices.push(make_vertex(pts[1], norm));
        vertices.push(make_vertex(pts[2], norm));
        vertices.push(make_vertex(pts[3], norm));
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }
    (vertices, indices)
}

/// Reusable unit quad mesh generator (4 vertices, 6 indices) for instanced 2D/3D quad grid rendering.
pub fn build_unit_quad_mesh<V, F>(mut make_vertex: F) -> (Vec<V>, Vec<u32>)
where
    F: FnMut([f32; 3], [f32; 3]) -> V,
{
    let norm = [0.0, 1.0, 0.0];
    let vertices = vec![
        make_vertex([0.0, 0.0, 0.0], norm),
        make_vertex([1.0, 0.0, 0.0], norm),
        make_vertex([0.0, 1.0, 0.0], norm),
        make_vertex([1.0, 1.0, 0.0], norm),
    ];
    let indices = vec![0, 2, 1, 1, 2, 3];
    (vertices, indices)
}
