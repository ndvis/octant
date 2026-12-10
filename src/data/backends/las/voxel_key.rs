//! COPC octree node keys: their bounds, ids and point spacing.

use super::copc::CopcInfo;

/// Octree node key `(level, x, y, z)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VoxelKey {
    pub level: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl VoxelKey {
    /// World-space AABB `[min, max]` of this node inside the COPC root cube.
    pub fn bounds(self, info: &CopcInfo) -> ([f64; 3], [f64; 3]) {
        let level = self.level.max(0) as u32;
        let side = (info.halfsize * 2.0) / (1u64.checked_shl(level).unwrap_or(u64::MAX) as f64);
        let root_min = [
            info.center[0] - info.halfsize,
            info.center[1] - info.halfsize,
            info.center[2] - info.halfsize,
        ];
        let min = [
            root_min[0] + f64::from(self.x) * side,
            root_min[1] + f64::from(self.y) * side,
            root_min[2] + f64::from(self.z) * side,
        ];
        let max = [min[0] + side, min[1] + side, min[2] + side];
        (min, max)
    }

    /// A unique id for the node: level (8 bits) and x, y, z (18 bits each). `None` past level
    /// 18 or outside it, where ids would collide; such nodes, a point apart at 2^18 cells a
    /// side, are never loaded.
    pub fn packed(self) -> Option<u64> {
        const AXIS_BITS: u32 = 18;
        let level = u32::try_from(self.level).ok().filter(|&l| l <= AXIS_BITS)?;
        let axis = |v: i32| u64::try_from(v).ok().filter(|&v| v < 1 << AXIS_BITS);
        let (x, y, z) = (axis(self.x)?, axis(self.y)?, axis(self.z)?);
        Some((u64::from(level) << 54) | (x << 36) | (y << 18) | z)
    }

    /// Nominal point spacing at this node's octree depth (`spacing / 2^level`).
    pub fn spacing(self, info: &CopcInfo) -> f64 {
        let level = self.level.max(0) as u32;
        let denom = 1u64.checked_shl(level).unwrap_or(u64::MAX) as f64;
        info.spacing / denom
    }
}
