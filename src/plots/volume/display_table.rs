//! A dense volume drawn in a display (`shaders/volume/reproject.wgsl`,
//! `plans/PROJECTION_CHOICE_PLAN.md` phase 8): the heatmap's table as an
//! `Rgba32Float` texture at binding 10 (per node the data's u, v and the flag
//! of the cell it starts), read through its `QuadDisplay` like the quad's.

use std::sync::{Mutex, RwLock};

use super::VolumeRenderer;
use super::textures::VolumeTextures;
use crate::plots::{HeatmapTable, QuadDisplay};

/// What a dense volume's bind group is rebuilt from when its table changes.
pub(super) struct DenseBinding {
    pub layout: wgpu::BindGroupLayout,
    pub sampler: wgpu::Sampler,
}

/// The table a volume draws through: which one (its nodes' address and
/// size), how it reads it, and a counter for the frame cache.
#[derive(Default)]
pub(super) struct TableState {
    key: Option<(usize, u32, u32)>,
    display: Option<QuadDisplay>,
    version: u64,
}

pub(super) type TableSlot = Mutex<TableState>;

/// The texture of `table`'s nodes (a 2 × 2 placeholder without one).
fn table_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    table: Option<&HeatmapTable>,
) -> wgpu::Texture {
    let (nx, ny) = table.map_or((2, 2), |t| (t.nx.max(2), t.ny.max(2)));
    let texels = table.map_or_else(|| vec![[0.0f32; 4]; 4], node_texels);
    let size = wgpu::Extent3d {
        width: nx,
        height: ny,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Volume Display Table"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        bytemuck::cast_slice(&texels),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(nx * 16),
            rows_per_image: Some(ny),
        },
        size,
    );
    texture
}

/// `table`'s nodes as texels: u, v, and the flag of the cell each starts
/// (`coords.wgsl` `table_lookup` keeps the flags after the nodes in `v`).
pub(super) fn node_texels(table: &HeatmapTable) -> Vec<[f32; 4]> {
    let (nx, ny) = (table.nx as usize, table.ny as usize);
    let nodes = nx * ny;
    (0..nodes)
        .map(|k| {
            let (i, j) = (k % nx, k / nx);
            let cell = (i + 1 < nx && j + 1 < ny).then(|| nodes + j * (nx - 1) + i);
            let flag = cell.and_then(|c| table.v.get(c)).copied().unwrap_or(0.0);
            let u = table.u.get(k).copied().unwrap_or(-2.0);
            let v = table.v.get(k).copied().unwrap_or(-2.0);
            [u, v, flag, 0.0]
        })
        .collect()
}

/// A dense volume's `@group(0)` with `table` (`pipeline::bind_group_layout`).
pub(super) fn dense_bind_group(
    device: &wgpu::Device,
    binding: &DenseBinding,
    uniforms: &wgpu::Buffer,
    textures: &VolumeTextures,
    table: &wgpu::TextureView,
) -> wgpu::BindGroup {
    let view = |binding, view| wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Volume Bind Group"),
        layout: &binding.layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            view(1, &textures.value_view),
            view(2, &textures.validity_view),
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(&binding.sampler),
            },
            view(4, &textures.blocks.view),
            view(10, table),
        ],
    })
}

/// A dense volume's first bind group, with no table.
pub(super) fn placeholder_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    binding: &DenseBinding,
    uniforms: &wgpu::Buffer,
    textures: &VolumeTextures,
) -> RwLock<wgpu::BindGroup> {
    let view = table_texture(device, queue, None).create_view(&Default::default());
    RwLock::new(dense_bind_group(device, binding, uniforms, textures, &view))
}

impl VolumeRenderer {
    /// Draws through `table` from now on (in its display), or in the data's
    /// own box without one. The same table again only takes its display (an
    /// orthographic turn); a bricked volume takes none.
    pub fn sync_display_table(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        table: Option<&HeatmapTable>,
    ) {
        let (Some(binding), Some(textures)) = (&self.dense, &self.textures) else {
            return;
        };
        let mut state = self.table.lock().unwrap_or_else(|p| p.into_inner());
        let key = table.map(|t| (t.u.as_ptr() as usize, t.nx, t.ny));
        let display = table.map(|t| t.display);
        if state.key == key {
            if state.display != display {
                state.display = display;
                state.version += 1;
            }
            return;
        }
        let view = table_texture(device, queue, table).create_view(&Default::default());
        let group = dense_bind_group(device, binding, &self.uniform_buffer, textures, &view);
        *self.bind_group.write().unwrap_or_else(|p| p.into_inner()) = group;
        *state = TableState {
            key,
            display,
            version: state.version + 1,
        };
    }

    /// Whether it draws through a display's table.
    pub fn is_reprojected(&self) -> bool {
        let state = self.table.lock().unwrap_or_else(|p| p.into_inner());
        state.display.is_some()
    }

    /// The uniforms' display fields, and the table's version for the frame key.
    pub(super) fn display_uniforms(&self, u: &mut super::VolumeUniforms) -> u64 {
        let state = self.table.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(d) = state.display {
            u.display_box = d.display_box;
            u.table_box = d.table_box;
            u.display_centre = [d.centre[0], d.centre[1], 0.0, 0.0];
            u.display_kind = [d.kind, 1, 0, 0];
        }
        state.version
    }
}

#[cfg(test)]
mod tests {
    use super::node_texels;
    use crate::plots::{HeatmapTable, QuadDisplay};

    #[test]
    fn each_node_carries_the_flag_of_the_cell_it_starts() {
        // 3 x 2 nodes: u, v per node, then flags of the 2 x 1 cells.
        let u = [0.0, 0.5, 1.0, 0.0, 0.5, 1.0];
        let v = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0, 1.0];
        let table = HeatmapTable {
            nx: 3,
            ny: 2,
            u: &u,
            v: &v,
            display: QuadDisplay::default(),
        };
        assert_eq!(
            node_texels(&table),
            vec![
                [0.0, 0.0, 0.0, 0.0],
                [0.5, 0.0, 1.0, 0.0],
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.5, 1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0, 0.0],
            ]
        );
    }
}
