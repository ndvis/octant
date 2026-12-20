//! Test-only: `display.wgsl` run in a compute pass over a list of points.

/// For each point of `input` (`lon, lat` in radians, then `x, y`): the
/// shader's forward of the lon/lat (`x, y, ok`) and inverse of the x/y
/// (`lon, lat, ok`), then `display_half_world`: seven values per point.
pub(crate) fn run(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    kind: u32,
    centre: [f32; 2],
    input: &[f32],
) -> Vec<f32> {
    use wgpu::util::DeviceExt;
    let source = format!(
        "{}\n{}\nconst KIND: u32 = {kind}u;\nconst CENTRE: vec2<f32> = vec2<f32>({:?}, {:?});\n{}",
        include_str!("shaders/common/display.wgsl"),
        include_str!("shaders/common/goode.wgsl"),
        centre[0],
        centre[1],
        r"
@group(0) @binding(0) var<storage, read> points: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> out: array<f32>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let k = id.x;
    if (k >= arrayLength(&points)) {
        return;
    }
    let p = points[k];
    let f = display_forward(KIND, CENTRE, p.xy);
    let i = display_inverse(KIND, CENTRE, p.zw);
    out[k * 7u] = f.x;
    out[k * 7u + 1u] = f.y;
    out[k * 7u + 2u] = f.z;
    out[k * 7u + 3u] = i.x;
    out[k * 7u + 4u] = i.y;
    out[k * 7u + 5u] = i.z;
    out[k * 7u + 6u] = display_half_world(KIND);
}
"
    );
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("display test"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let points = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(input),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let n = input.len() / 4;
    let size = (n * 7 * 4) as u64;
    let out = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: points.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: out.as_entire_binding(),
            },
        ],
    });
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(n.div_ceil(64) as u32, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&out, 0, &staging, 0, size);
    queue.submit([encoder.finish()]);
    staging.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).ok();
    let Ok(bytes) = staging.slice(..).get_mapped_range() else {
        return Vec::new();
    };
    bytemuck::cast_slice(&bytes).to_vec()
}
