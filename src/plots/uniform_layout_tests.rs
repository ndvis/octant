//! The uniform blocks the plots upload match their WGSL structs.

use super::shader_tests::SHADERS;

/// Size of WGSL struct `name` in shader `shader` of `SHADERS`, and its
/// members' names and offsets.
fn wgsl_layout(shader: &str, name: &str) -> (usize, Vec<(String, usize)>) {
    use wgpu::naga;
    let Some((_, source)) = SHADERS.iter().find(|(n, _)| *n == shader) else {
        panic!("no shader {shader}");
    };
    let module = naga::front::wgsl::parse_str(source).expect("shader parses");
    let mut layouter = naga::proc::Layouter::default();
    layouter.update(module.to_ctx()).expect("layout");
    let Some((handle, ty)) = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some(name))
    else {
        panic!("no struct {name} in {shader}");
    };
    let members = match &ty.inner {
        naga::TypeInner::Struct { members, .. } => members
            .iter()
            .map(|m| (m.name.clone().unwrap_or_default(), m.offset as usize))
            .collect(),
        _ => Vec::new(),
    };
    (layouter[handle].size as usize, members)
}

fn wgsl_size(shader: &str, name: &str) -> usize {
    wgsl_layout(shader, name).0
}

/// The heightfield uniforms match field by field, not only in size: two
/// swapped fields of the same size would pass a size check.
#[test]
fn mesh3d_uniform_offsets_match_wgsl() {
    use super::Mesh3DUniforms as U;
    use std::mem::offset_of;
    let rust = [
        ("camera", offset_of!(U, camera)),
        ("slice", offset_of!(U, slice)),
        (
            "displacement_strength",
            offset_of!(U, displacement_strength),
        ),
        ("mode", offset_of!(U, mode)),
        ("width", offset_of!(U, width)),
        ("height", offset_of!(U, height)),
        ("coord_mode", offset_of!(U, coord_mode)),
        ("height_flags", offset_of!(U, height_flags)),
        ("lon_bounds", offset_of!(U, lon_bounds)),
        ("lat_bounds", offset_of!(U, lat_bounds)),
        ("height_range", offset_of!(U, height_range)),
        ("tile_bounds", offset_of!(U, tile_bounds)),
        ("hole_bounds", offset_of!(U, hole_bounds)),
        ("color", offset_of!(U, color)),
    ]
    .map(|(n, o)| (n.to_string(), o));
    for shader in ["surface", "sphere"] {
        let (_, wgsl) = wgsl_layout(shader, "Uniforms");
        assert_eq!(wgsl, rust, "{shader} Uniforms");
    }
}

/// The `Points` uniforms and pick parameters match field by field, not only in size.
#[test]
fn points_uniform_offsets_match_wgsl() {
    use super::points_types::{PickParams, PointsUniforms as U};
    use std::mem::offset_of;
    let rust = [
        ("camera", offset_of!(U, camera)),
        ("slice", offset_of!(U, slice)),
        ("batch_offset", offset_of!(U, batch_offset)),
        ("extent_scale", offset_of!(U, extent_scale)),
        ("render_params", offset_of!(U, render_params)),
        ("size_params", offset_of!(U, size_params)),
        ("viewport", offset_of!(U, viewport)),
        ("color", offset_of!(U, color)),
    ]
    .map(|(n, o)| (n.to_string(), o));
    for shader in ["points", "points_cull", "points_pick"] {
        let (_, wgsl) = wgsl_layout(shader, "Uniforms");
        assert_eq!(wgsl, rust, "{shader} Uniforms");
    }
    let pick_rust = [
        ("cursor_px", offset_of!(PickParams, cursor_px)),
        ("min_radius_px", offset_of!(PickParams, min_radius_px)),
        ("_pad", offset_of!(PickParams, _pad)),
    ]
    .map(|(n, o)| (n.to_string(), o));
    let (_, pick_wgsl) = wgsl_layout("points_pick", "PickParams");
    assert_eq!(pick_wgsl, pick_rust, "points_pick PickParams");
}

/// The 3D uniform blocks match their WGSL structs.
#[test]
fn uniform_layouts_match_wgsl() {
    use std::mem::size_of;
    let blocks = [
        (
            "surface",
            "Camera",
            size_of::<super::camera::CameraUniform>(),
        ),
        ("surface", "Uniforms", size_of::<super::Mesh3DUniforms>()),
        ("sphere", "Uniforms", size_of::<super::Mesh3DUniforms>()),
        (
            "point_cloud",
            "Uniforms",
            size_of::<super::point_cloud_types::PointCloudUniforms>(),
        ),
        (
            "points",
            "Uniforms",
            size_of::<super::points_types::PointsUniforms>(),
        ),
        (
            "points_pick",
            "PickParams",
            size_of::<super::points_pick::PickParams>(),
        ),
        (
            "coastline",
            "CoastlineUniforms",
            size_of::<super::coastline::types::CoastlineUniforms>(),
        ),
        (
            "coastline_3d",
            "Coastline3DUniforms",
            size_of::<super::coastline::types::Coastline3DUniforms>(),
        ),
        (
            "channels",
            "Channel",
            size_of::<super::channel_params::ChannelGpu>(),
        ),
        (
            "channels",
            "ChannelParams",
            size_of::<super::ChannelParams>(),
        ),
    ];
    for (shader, name, size) in blocks {
        assert_eq!(wgsl_size(shader, name), size, "{shader} {name}");
    }
}

/// The heatmap's uniforms match `heatmap.wgsl` `Uniforms` (`quad` then
/// `color`) in size, and its quad fields `QuadUniforms` field by field.
#[test]
fn heatmap_uniform_offsets_match_wgsl() {
    use super::quad::HeatmapUniforms as U;
    use std::mem::{offset_of, size_of};
    let quad_rust = [
        ("pan", offset_of!(U, pan)),
        ("zoom", offset_of!(U, zoom)),
        ("coord_mode", offset_of!(U, coord_mode)),
        ("aspect_scale", offset_of!(U, aspect_scale)),
        ("width", offset_of!(U, width)),
        ("height", offset_of!(U, height)),
        ("tile_bounds", offset_of!(U, tile_bounds)),
        ("lut_size_x", offset_of!(U, lut_size_x)),
        ("lut_size_y", offset_of!(U, lut_size_y)),
        ("display", offset_of!(U, display)),
        ("_pad1", offset_of!(U, _pad1)),
        ("display_box", offset_of!(U, display_box)),
        ("table_box", offset_of!(U, table_box)),
        ("display_centre", offset_of!(U, display_centre)),
        ("slice", offset_of!(U, slice)),
    ]
    .map(|(n, o)| (n.to_string(), o));
    let (_, quad_wgsl) = wgsl_layout("heatmap", "QuadUniforms");
    assert_eq!(quad_wgsl, quad_rust, "heatmap QuadUniforms");
    let (size, members) = wgsl_layout("heatmap", "Uniforms");
    let color = ("color".to_string(), offset_of!(U, color));
    assert_eq!(members, vec![("quad".to_string(), 0), color]);
    assert_eq!(size, size_of::<U>());
}
