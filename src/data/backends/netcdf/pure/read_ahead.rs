//! Read-ahead for remote and browser-local files: HDF5 makes many small reads close
//! together (object headers, heaps, B-tree nodes, small chunks), each a round trip if sent
//! alone. Reads smaller than a block are served from aligned `BLOCK`-byte blocks, fetched
//! once and kept (the last `KEPT` of them); larger reads go to the source as they are.
//! Blocks missed one after another (a chunk index walked through the file, a run of
//! chunks) are fetched several at a time, twice as many each time up to `MAX_SPAN`.
//! A miss far from the last one (a time series' chunk and its index node, one per time
//! row) fetches only the `PAGE`s it needs: a block there would be read for a few KB.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use hdf5_pure::{FormatError, Source};

pub const BLOCK: u64 = 256 << 10;
/// Blocks kept: 16 MiB.
const KEPT: usize = 64;
/// Most blocks fetched at once: 4 MiB, a quarter of those kept.
const MAX_SPAN: u64 = 16;
/// What an isolated miss fetches: a B-tree node's header and body, or a small chunk.
const PAGE: u64 = 16 << 10;
/// Pages kept: 8 MiB.
const KEPT_PAGES: usize = 512;

/// Fetched bytes kept, by index; past `limit` the oldest fetched is dropped first (a hit
/// does not renew it: reads move on through a file, rarely back).
#[derive(Default)]
struct Fetched {
    pieces: HashMap<u64, Arc<[u8]>>,
    order: VecDeque<u64>,
}

impl Fetched {
    fn keep(&mut self, index: u64, piece: Arc<[u8]>, limit: usize) {
        if self.pieces.insert(index, piece).is_none() {
            self.order.push_back(index);
        }
        while self.order.len() > limit {
            if let Some(old) = self.order.pop_front() {
                self.pieces.remove(&old);
            }
        }
    }
}

#[derive(Default)]
struct Kept {
    blocks: Fetched,
    pages: Fetched,
    /// The block after the last block fetch, and how many blocks that fetch took.
    next: u64,
    span: u64,
    /// The block of the last miss.
    last_miss: Option<u64>,
}

impl Kept {
    /// How many blocks to fetch from `index` on: twice the last fetch when `index`
    /// follows it, else one; never past a block already kept or the file's `blocks`.
    fn span_from(&mut self, index: u64, blocks: u64) -> u64 {
        let wanted = match index == self.next {
            true => (self.span * 2).clamp(1, MAX_SPAN),
            false => 1,
        };
        let free = (1..wanted)
            .take_while(|n| index + n < blocks && !self.blocks.pieces.contains_key(&(index + n)))
            .count() as u64;
        self.span = free + 1;
        self.next = index + self.span;
        self.span
    }

    /// Whether a miss in block `index` continues the misses before it (the same block,
    /// the next one, or the block a run of fetches stopped at): those fetch blocks.
    fn near(&mut self, index: u64) -> bool {
        let last = self.last_miss.replace(index);
        index == self.next || last.is_some_and(|l| index == l || index == l + 1)
    }
}

/// A file `len` bytes long, `fetch(offset, length)` reading its bytes.
pub struct ReadAhead<F> {
    len: u64,
    fetch: F,
    kept: Mutex<Kept>,
}

impl<F: Fn(u64, u64) -> Result<Vec<u8>, FormatError>> ReadAhead<F> {
    pub fn new(len: u64, fetch: F) -> Self {
        Self {
            len,
            fetch,
            kept: Mutex::default(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The kept or fetched bytes holding `at` (a block or a page), and where they start;
    /// a page fetch covers `at..end` within its block.
    fn piece(&self, at: u64, end: u64) -> Result<(Arc<[u8]>, u64), FormatError> {
        let (index, page) = (at / BLOCK, at / PAGE);
        let span = {
            let mut kept = self.lock();
            if let Some(block) = kept.blocks.pieces.get(&index) {
                return Ok((block.clone(), index * BLOCK));
            }
            if let Some(piece) = kept.pages.pieces.get(&page) {
                return Ok((piece.clone(), page * PAGE));
            }
            kept.near(index)
                .then(|| kept.span_from(index, self.len.div_ceil(BLOCK)))
        };
        let (start, length, size) = match span {
            Some(span) => (index * BLOCK, span * BLOCK, BLOCK),
            None => {
                let stop = end.min((index + 1) * BLOCK);
                let pages = (stop - 1) / PAGE + 1 - page;
                (page * PAGE, pages * PAGE, PAGE)
            }
        };
        let expected = length.min(self.len.saturating_sub(start));
        if expected == 0 {
            return Err(FormatError::Source("Read past the end of the file".into()));
        }
        let bytes = (self.fetch)(start, expected)?;
        if (bytes.len() as u64) != expected {
            return Err(FormatError::Source("Short read".into()));
        }
        let mut kept = self.lock();
        let mut first = None;
        for (n, part) in bytes.chunks(size as usize).enumerate() {
            let piece: Arc<[u8]> = part.into();
            first.get_or_insert_with(|| piece.clone());
            let key = start / size + n as u64;
            match span {
                Some(_) => kept.blocks.keep(key, piece, KEPT),
                None => kept.pages.keep(key, piece, KEPT_PAGES),
            }
        }
        let first =
            first.ok_or_else(|| FormatError::Source("Read past the end of the file".into()));
        Ok((first?, start))
    }
}

impl<F: Fn(u64, u64) -> Result<Vec<u8>, FormatError>> Source for ReadAhead<F> {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), FormatError> {
        let end = offset
            .checked_add(buf.len() as u64)
            .filter(|&e| e <= self.len)
            .ok_or_else(|| FormatError::Source("Read past the end of the file".into()))?;
        if buf.is_empty() {
            return Ok(());
        }
        if buf.len() as u64 >= BLOCK {
            return copy_all(&(self.fetch)(offset, buf.len() as u64)?, buf);
        }
        let mut at = offset;
        while at < end {
            let (piece, start) = self.piece(at, end)?;
            let from = (at - start) as usize;
            let to = (end.min(start + piece.len() as u64) - start) as usize;
            let Some(part) = piece.get(from..to).filter(|p| !p.is_empty()) else {
                return Err(FormatError::Source("Read past the end of the file".into()));
            };
            let done = (at - offset) as usize;
            buf[done..done + part.len()].copy_from_slice(part);
            at += part.len() as u64;
        }
        Ok(())
    }
}

/// A [`Source`] whose reads may also skip the read-ahead: reads at least a `BLOCK` apart
/// (a classic file's records) would each fetch a page or a block and keep none for long.
pub trait RangeSource: Source {
    /// Fills `buf` from `offset`, straight from the file.
    fn read_direct(&self, offset: u64, buf: &mut [u8]) -> Result<(), FormatError> {
        self.read_at(offset, buf)
    }
}

impl<F: Fn(u64, u64) -> Result<Vec<u8>, FormatError>> RangeSource for ReadAhead<F> {
    fn read_direct(&self, offset: u64, buf: &mut [u8]) -> Result<(), FormatError> {
        offset
            .checked_add(buf.len() as u64)
            .filter(|&e| e <= self.len)
            .ok_or_else(|| FormatError::Source("Read past the end of the file".into()))?;
        if buf.is_empty() {
            return Ok(());
        }
        copy_all(&(self.fetch)(offset, buf.len() as u64)?, buf)
    }
}

/// A file on disk reads nothing ahead.
#[cfg(not(target_arch = "wasm32"))]
impl<R: std::io::Read + std::io::Seek> RangeSource for hdf5_pure::ReadSeekSource<R> {}

fn copy_all(bytes: &[u8], buf: &mut [u8]) -> Result<(), FormatError> {
    if bytes.len() != buf.len() {
        return Err(FormatError::Source("Short read".into()));
    }
    buf.copy_from_slice(bytes);
    Ok(())
}

#[cfg(test)]
#[path = "read_ahead_tests.rs"]
mod tests;
