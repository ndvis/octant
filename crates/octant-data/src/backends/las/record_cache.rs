//! The LAS store's cache of decoded chunks: least recently used entries no loaded batch holds
//! are dropped past its limit (the app's cache share).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::attributes::LasField;
use super::columns::Bounds;
use super::records::Column;

/// Cache limit until the app sets its share (`PointBatchSource::set_cache_limit`).
pub const DEFAULT_RECORD_CACHE_BYTES: usize = 512 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Key {
    /// Bytes as stored in the file.
    Stored(u64),
    /// Every field's records (hover).
    Records(u64),
    Positions(u64),
    Column(u64, LasField),
}

#[derive(Clone)]
pub(super) enum Value {
    Bytes(Arc<[u8]>),
    Positions(Arc<[f32]>, Bounds),
    Column(Column),
}

impl Value {
    fn size(&self) -> usize {
        match self {
            Self::Bytes(b) => b.len(),
            Self::Positions(p, _) | Self::Column((p, _)) => p.len().saturating_mul(4),
        }
    }

    /// Whether a loaded batch still holds it (dropping it would free nothing).
    fn in_use(&self) -> bool {
        match self {
            Self::Bytes(b) => Arc::strong_count(b) > 1,
            Self::Positions(p, _) | Self::Column((p, _)) => Arc::strong_count(p) > 1,
        }
    }
}

/// Least recently used entries not in use are dropped past `limit` bytes.
pub struct RecordCache {
    /// Each entry and the tick it was last used at.
    entries: HashMap<Key, (Value, u64)>,
    /// Keys by the tick they were last used at, least recent first.
    order: BTreeMap<u64, Key>,
    tick: u64,
    /// Bytes held, read without the cache's lock (`LasBlockStore::cached_bytes`).
    bytes: Arc<AtomicUsize>,
    limit: usize,
}

impl Default for RecordCache {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            order: BTreeMap::new(),
            tick: 0,
            bytes: Arc::default(),
            limit: DEFAULT_RECORD_CACHE_BYTES,
        }
    }
}

impl RecordCache {
    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    pub(super) fn get(&mut self, key: Key) -> Option<Value> {
        let tick = self.next_tick();
        let (value, used) = self.entries.get_mut(&key)?;
        self.order.remove(used);
        *used = tick;
        self.order.insert(tick, key);
        Some(value.clone())
    }

    pub(super) fn insert(&mut self, key: Key, value: Value) {
        let tick = self.next_tick();
        self.bytes.fetch_add(value.size(), Ordering::Relaxed);
        if let Some((old, used)) = self.entries.insert(key, (value, tick)) {
            self.order.remove(&used);
            self.bytes.fetch_sub(old.size(), Ordering::Relaxed);
        }
        self.order.insert(tick, key);
        self.trim();
    }

    /// Drops least recently used entries no batch holds until under the limit.
    fn trim(&mut self) {
        let mut excess = self.bytes().saturating_sub(self.limit);
        if excess == 0 {
            return;
        }
        let mut gone = Vec::new();
        for (&tick, key) in &self.order {
            match self.entries.get(key) {
                Some((v, _)) if v.in_use() => continue,
                Some((v, _)) => excess = excess.saturating_sub(v.size()),
                None => {}
            }
            gone.push(tick);
            if excess == 0 {
                break;
            }
        }
        for tick in gone {
            if let Some(key) = self.order.remove(&tick)
                && let Some((v, _)) = self.entries.remove(&key)
            {
                self.bytes.fetch_sub(v.size(), Ordering::Relaxed);
            }
        }
    }

    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
        self.trim();
    }

    pub fn bytes(&self) -> usize {
        self.bytes.load(Ordering::Relaxed)
    }

    /// The byte count, to read without this cache's lock.
    pub fn bytes_handle(&self) -> Arc<AtomicUsize> {
        self.bytes.clone()
    }
}

#[cfg(test)]
#[path = "records_tests.rs"]
mod tests;
