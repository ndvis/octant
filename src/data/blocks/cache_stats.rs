//! How often the block cache answered.

use super::cache::BlockCache;

impl BlockCache {
    pub fn hits(&self) -> u64 {
        self.hits
    }

    pub fn misses(&self) -> u64 {
        self.misses
    }

    pub fn hit_rate(&self) -> f32 {
        match self.hits + self.misses {
            0 => 100.0,
            total => self.hits as f32 / total as f32 * 100.0,
        }
    }
}
