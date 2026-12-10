//! COPC (Cloud Optimized Point Cloud) info VLR and hierarchy pages.
//!
//! Layout per COPC 1.0:
//! - VLR `user_id = "copc"`, `record_id = 1`, 160 bytes:
//!   center `[f64; 3]`, halfsize `f64`, spacing `f64`,
//!   root_hier_offset `u64`, root_hier_size `u64`,
//!   gpstime_minimum `f64`, gpstime_maximum `f64`, reserved `[u64; 11]`.
//! - Hierarchy page (EVLR or byte range): sequence of 32-byte entries:
//!   `VoxelKey { level: i32, x: i32, y: i32, z: i32 }`,
//!   `offset: u64`, `byte_size: i32`, `point_count: i32` (`-1` = child page).

use std::collections::{BTreeMap, BTreeSet};

use hdf5_pure::FormatError;

use crate::data::backends::netcdf::pure::read_ahead::RangeSource;

use super::bytes::{f64_at, i32_at, u64_at};
pub use super::voxel_key::VoxelKey;

pub const COPC_INFO_SIZE: usize = 160;
pub const HIERARCHY_ENTRY_SIZE: usize = 32;
/// Largest hierarchy page read (two million entries).
pub const MAX_HIERARCHY_PAGE_BYTES: u64 = 64 * 1024 * 1024;
/// Most entries (nodes and pages) a hierarchy may hold, so a hostile file cannot grow it
/// without end (real files list thousands to a few hundred thousand nodes).
pub const MAX_HIERARCHY_ENTRIES: usize = 1 << 22;

/// Parsed COPC info VLR (`copc` / record id 1).
#[derive(Debug, Clone)]
pub struct CopcInfo {
    pub center: [f64; 3],
    pub halfsize: f64,
    pub spacing: f64,
    pub root_hier_offset: u64,
    pub root_hier_size: u64,
    pub gpstime_minimum: f64,
    pub gpstime_maximum: f64,
}

impl CopcInfo {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        if data.len() < COPC_INFO_SIZE {
            return Err(format!(
                "COPC info VLR too short ({} bytes, expected {COPC_INFO_SIZE})",
                data.len()
            ));
        }
        let info = Self {
            center: [f64_at(data, 0), f64_at(data, 8), f64_at(data, 16)],
            halfsize: f64_at(data, 24),
            spacing: f64_at(data, 32),
            root_hier_offset: u64_at(data, 40),
            root_hier_size: u64_at(data, 48),
            gpstime_minimum: f64_at(data, 56),
            gpstime_maximum: f64_at(data, 64),
        };
        let finite = info.center.iter().all(|c| c.is_finite()) && info.spacing.is_finite();
        if !finite || !info.halfsize.is_finite() || info.halfsize <= 0.0 {
            return Err(format!(
                "Invalid COPC octree: center {:?}, halfsize {}, spacing {}",
                info.center, info.halfsize, info.spacing
            ));
        }
        Ok(info)
    }
}

/// One 32-byte entry in a COPC hierarchy page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HierarchyEntry {
    pub key: VoxelKey,
    pub offset: u64,
    pub byte_size: i32,
    /// Point count for a data node (`>= 0`), or `-1` for a child hierarchy page.
    pub point_count: i32,
}

impl HierarchyEntry {
    pub fn is_child_page(self) -> bool {
        self.point_count == -1
    }

    pub fn point_count_usize(self) -> usize {
        usize::try_from(self.point_count).unwrap_or(0)
    }
}

/// Lazily expanded COPC octree hierarchy.
#[derive(Debug, Clone, Default)]
pub struct CopcHierarchy {
    pub nodes: BTreeMap<VoxelKey, HierarchyEntry>,
    pub pending_pages: BTreeMap<VoxelKey, HierarchyEntry>,
    /// Offsets of the pages read, so a page listed again (a malformed or hostile file) is
    /// never read twice and expansion always ends.
    loaded_pages: BTreeSet<u64>,
}

impl CopcHierarchy {
    /// Reads the root hierarchy page from `source`.
    pub fn read_root(source: &dyn RangeSource, info: &CopcInfo) -> Result<Self, String> {
        let mut hier = Self::default();
        hier.load_page(source, info.root_hier_offset, info.root_hier_size)?;
        Ok(hier)
    }

    /// Reads one hierarchy page at `(offset, byte_size)` and merges its entries.
    pub fn load_page(
        &mut self,
        source: &dyn RangeSource,
        offset: u64,
        byte_size: u64,
    ) -> Result<(), String> {
        if self.loaded_pages.contains(&offset) {
            return Ok(());
        }
        if byte_size > MAX_HIERARCHY_PAGE_BYTES {
            return Err(format!(
                "COPC hierarchy page of {byte_size} bytes is larger than {MAX_HIERARCHY_PAGE_BYTES}"
            ));
        }
        let size = usize::try_from(byte_size)
            .ok()
            .filter(|_| {
                offset
                    .checked_add(byte_size)
                    .is_some_and(|end| end <= source.len())
            })
            .ok_or_else(|| "COPC hierarchy page lies past the end of the file".to_string())?;
        if size == 0 || !size.is_multiple_of(HIERARCHY_ENTRY_SIZE) {
            return Err(format!("Invalid COPC hierarchy page size: {size}"));
        }
        let held = self.nodes.len().saturating_add(self.pending_pages.len());
        if held.saturating_add(size / HIERARCHY_ENTRY_SIZE) > MAX_HIERARCHY_ENTRIES {
            return Err(format!(
                "COPC hierarchy lists more than {MAX_HIERARCHY_ENTRIES} entries"
            ));
        }
        let mut buf = vec![0u8; size];
        source
            .read_direct(offset, &mut buf)
            .map_err(|e: FormatError| format!("Failed to read COPC hierarchy page: {e}"))?;
        // Marked once read: a failed read is tried again by the next expansion.
        self.loaded_pages.insert(offset);
        for chunk in buf.as_chunks::<HIERARCHY_ENTRY_SIZE>().0 {
            let entry = parse_entry(chunk);
            if entry.is_child_page() {
                self.pending_pages.insert(entry.key, entry);
            } else if entry.point_count > 0 && entry.byte_size > 0 {
                self.nodes.insert(entry.key, entry);
            }
        }
        Ok(())
    }

    /// Expands all pending child pages whose level is `<= max_level` (or all if `None`).
    pub fn expand_pages(
        &mut self,
        source: &dyn RangeSource,
        max_level: Option<i32>,
    ) -> Result<(), String> {
        self.expand_pages_where(source, |e| max_level.is_none_or(|lim| e.key.level <= lim))
    }

    /// Expands the pending child pages `want` accepts, and theirs in turn.
    pub fn expand_pages_where(
        &mut self,
        source: &dyn RangeSource,
        want: impl Fn(&HierarchyEntry) -> bool,
    ) -> Result<(), String> {
        loop {
            let to_load: Vec<HierarchyEntry> = self
                .pending_pages
                .values()
                .copied()
                .filter(|e| want(e))
                .collect();
            if to_load.is_empty() {
                break;
            }
            for page in to_load {
                self.pending_pages.remove(&page.key);
                let byte_size = u64::try_from(page.byte_size).unwrap_or(0);
                if byte_size > 0
                    && let Err(e) = self.load_page(source, page.offset, byte_size)
                {
                    // Kept pending, so a later refinement reads it again.
                    self.pending_pages.insert(page.key, page);
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    /// Selects nodes breadth-first (coarsest level first) up to `point_budget`.
    pub fn select_by_budget(&self, point_budget: usize) -> Vec<HierarchyEntry> {
        let mut selected = Vec::new();
        let mut total = 0usize;
        // BTreeMap<VoxelKey, _> orders by `level` ascending first.
        for entry in self.nodes.values() {
            let count = entry.point_count_usize();
            if count == 0 {
                continue;
            }
            if total > 0 && total.saturating_add(count) > point_budget {
                continue;
            }
            total = total.saturating_add(count);
            selected.push(*entry);
            if total >= point_budget {
                break;
            }
        }
        selected
    }
}

fn parse_entry(b: &[u8]) -> HierarchyEntry {
    HierarchyEntry {
        key: VoxelKey {
            level: i32_at(b, 0),
            x: i32_at(b, 4),
            y: i32_at(b, 8),
            z: i32_at(b, 12),
        },
        offset: u64_at(b, 16),
        byte_size: i32_at(b, 24),
        point_count: i32_at(b, 28),
    }
}
