//! When the base volume is bricked, and building its bricks for a plot: the
//! plotted window on level 0's grid, the root bricks (the plotted level's, or
//! coarser when they would fill more than half the atlas), the atlas and the
//! uniforms placing it all for the shader.

use super::Lod;
use super::placement::table_window;
use super::select::root_bricks;
use crate::app::OctantApp;
use crate::app::detail::plot_hash;
use crate::data::multiscale::bricks::{BRICK, BrickKey, Bricks, table_cells};
use crate::plots::PlotType;
use crate::plots::volume::bricks::AtlasTexel;
use crate::plots::volume::bricks::MAX_LEVELS;

/// Most table cells (64^3 level-0 voxels each): 256 MiB of table, on the
/// CPU and the GPU alike.
const TABLE_CELLS: usize = 1 << 26;

/// Why a plot that asked for detail by view stays dense (a notice).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Off {
    /// Its roots (first) would fill more than half the atlas's slots.
    Roots(usize, usize),
    /// Its levels do not brick the table (`Bricks::aligned`).
    Uneven,
    /// Integer values an f16 atlas would merge (`wide_integers`).
    WideIntegers,
    /// The GPU cannot run the bricked shader (`reset.rs`).
    Unsupported,
    /// The table of `grid` cells is past the GPU's 3D texture size (`max`).
    TooLarge([u32; 3], u32),
}

/// Atlas slots per axis: 384 bricks (220 MiB) on the desktop, 192 on the
/// web's smaller memory; twice the desktop's on a GPU with its own memory
/// (`atlas_slots`).
#[cfg(not(target_arch = "wasm32"))]
pub const SLOTS: [u32; 3] = [8, 8, 6];
#[cfg(target_arch = "wasm32")]
pub const SLOTS: [u32; 3] = [8, 8, 3];

/// The atlas's slots on `adapter` for `texel`s: `SLOTS`, doubled on a
/// discrete GPU (integrated ones share the system's memory), doubled again
/// for byte texels (the same memory as f16's).
fn atlas_slots(adapter: Option<&wgpu::Adapter>, texel: AtlasTexel) -> [u32; 3] {
    let discrete =
        adapter.is_some_and(|a| a.get_info().device_type == wgpu::DeviceType::DiscreteGpu);
    let gpu = if discrete && cfg!(not(target_arch = "wasm32")) {
        2
    } else {
        1
    };
    let byte = if texel == AtlasTexel::Byte { 2 } else { 1 };
    [SLOTS[0], SLOTS[1], SLOTS[2] * gpu * byte]
}

/// `slots` with fewer layers along z until every resident brick's block
/// (`f32` values of `channels` channels) fits in half of a cache of
/// `cache_bytes`: neighbours' aprons and the hover read placed bricks'
/// blocks from the cache, so an atlas holding more than it keeps would
/// show seams.
fn cached_slots(slots: [u32; 3], cache_bytes: usize, channels: usize) -> [u32; 3] {
    let brick = ((BRICK as usize).pow(3) * std::mem::size_of::<f32>()).saturating_mul(channels);
    let layer = (slots[0] as usize)
        .saturating_mul(slots[1] as usize)
        .saturating_mul(brick)
        .max(1);
    let z = (cache_bytes / 2 / layer).clamp(1, slots[2] as usize);
    [slots[0], slots[1], z as u32]
}

/// The finest level from `start` on (within `MAX_LEVELS`) that bricks the
/// table and whose roots over `window` fit in half of `slot_count` slots.
/// When none fits, reports `start`'s (the plotted level's) root count.
fn choose_roots(
    bricks: &Bricks<'_>,
    start: usize,
    window: &[std::ops::Range<u32>; 3],
    slot_count: usize,
) -> Result<(usize, Vec<BrickKey>), Off> {
    let limit = bricks.set.len().min(MAX_LEVELS);
    if start >= limit || !bricks.aligned(start + 1) {
        return Err(Off::Uneven);
    }
    let cap = slot_count / 2;
    let mut plotted_count = 0;
    for level in start..limit {
        if level > start && !bricks.aligned(level + 1) {
            break;
        }
        let roots = root_bricks(bricks, level, window);
        if roots.len() <= cap {
            return Ok((level, roots));
        }
        if level == start {
            plotted_count = roots.len();
        }
    }
    Err(Off::Roots(plotted_count, slot_count))
}

impl OctantApp {
    /// The plot the bricks belong to, when the base layer is bricked: "Detail
    /// by view" on, a volume (composites too) at rest, in any mode,
    /// reading a level of a multiscale variable chosen by Auto, not animated
    /// along x, y or z.
    pub(super) fn volume_lod_context(&self, plot_type: PlotType) -> Option<u64> {
        let base = &self.layers.base;
        let plotted = base.selection();
        let var = plotted.variable_info()?;
        let (x, y, z) = crate::app::DimConfig::resolve_spatial_dims(var, &plotted.dim_config);
        let spatial = [x?, y?, z?];
        let animated_space = plotted.animated_dim().is_some_and(|a| spatial.contains(&a));
        let volume = &self.view.plot_configs.volume;
        let bricked = volume.lod
            && plot_type == PlotType::Volume
            && !self.playback.is_playing
            && plotted.level.is_auto()
            && var
                .multiscale
                .as_ref()
                .is_some_and(|r| r.level < MAX_LEVELS)
            && !animated_space
            && base.data.volume.is_some();
        let step = self.playback.current_timestep;
        // Composite settings recolor the bricks once they rest
        // (`composite.rs` `recolor_volume_lod`), not on every change.
        bricked.then(|| {
            plot_hash(
                plotted,
                self.data.coordinates_revision,
                step,
                &base.data.flipped_dims,
                None,
            )
        })
    }

    /// The plotted volume's bricks; `Err` when they are not drawn.
    pub(super) fn build_lod(&self) -> Option<Result<Lod, Off>> {
        let plotted = self.plotted();
        let var = plotted.variable_info()?;
        let r = var.multiscale.as_ref()?;
        let (Some(x), Some(y), Some(z)) =
            crate::app::DimConfig::resolve_spatial_dims(var, &plotted.dim_config)
        else {
            return None;
        };
        let dims = [x, y, z];
        let (place, flip) = self.lod_placement(dims)?;
        let bricks = Bricks { set: &r.set, dims };
        let grid = bricks.grid();
        // A table past `TABLE_CELLS` (a level 0 beyond ~26k voxels a side on
        // average) stays on the dense path rather than allocate it.
        if table_cells(grid).is_none_or(|c| c > TABLE_CELLS) {
            log::warn!("Volume LOD off: a table of {grid:?} cells is too large");
            return None;
        }
        if !bricks.aligned(r.level + 1) {
            return Some(Err(Off::Uneven));
        }
        let window = table_window(&place, grid);
        if window.iter().any(|r| r.is_empty()) {
            return None;
        }
        // A composite whose plotted block left the cache stays dense.
        let composite = match self.composite_lod(dims) {
            Some(Ok(c)) => Some(c),
            Some(Err(())) => return None,
            None => None,
        };
        let (texel, (offset, scale)) =
            match self.atlas_encoding(&var.data_type, composite.is_some())? {
                Ok(encoding) => encoding,
                Err(off) => return Some(Err(off)),
            };
        let slots = self.lod_slots(var, texel, composite.is_some());
        let slot_count = table_cells(slots)?;
        let (root_level, roots) = match choose_roots(&bricks, r.level, &window, slot_count) {
            Ok(chosen) => chosen,
            Err(off) => return Some(Err(off)),
        };
        let mut lod = Lod::new(r.set.clone(), dims, root_level, slots, texel);
        (lod.place, lod.flip, lod.window, lod.roots) = (place, flip, window, roots);
        (lod.offset, lod.scale, lod.composite) = (offset, scale, composite);
        Some(Ok(lod))
    }

    /// Atlas slots for `var` holding `texel`s (and all channels when
    /// `composite`), bounded by the block cache.
    fn lod_slots(
        &self,
        var: &crate::data::VariableInfo,
        texel: AtlasTexel,
        composite: bool,
    ) -> [u32; 3] {
        let adapter = self.wgpu_render_state.as_ref().map(|rs| &rs.adapter);
        // A composite brick's block holds every channel.
        let channels = composite
            .then(|| self.layer_channel_dim(crate::app::layers::LayerId::BASE))
            .flatten()
            .and_then(|c| var.shape.get(c))
            .map_or(1, |&n| usize::try_from(n).unwrap_or(usize::MAX).max(1));
        cached_slots(
            atlas_slots(adapter, texel),
            self.data.block_cache.max_bytes(),
            channels,
        )
    }
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod setup_tests;
