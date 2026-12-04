//! What `ReadAhead` fetches: blocks for reads close together, growing runs for misses in a
//! row, pages for isolated misses.

use std::cell::RefCell;

use hdf5_pure::Source;

use super::{BLOCK, PAGE, ReadAhead};

/// A file of `len` bytes and the `(offset, length)` of every fetch from it.
struct File {
    bytes: Vec<u8>,
    fetches: RefCell<Vec<(u64, u64)>>,
}

impl File {
    fn new(len: u64) -> Self {
        let bytes = (0..len).map(|i| (i % 251) as u8).collect();
        Self {
            bytes,
            fetches: RefCell::default(),
        }
    }

    fn ahead(
        &self,
    ) -> ReadAhead<impl Fn(u64, u64) -> Result<Vec<u8>, hdf5_pure::FormatError> + '_> {
        let len = self.bytes.len() as u64;
        ReadAhead::new(len, move |offset, length| {
            self.fetches.borrow_mut().push((offset, length));
            Ok(self.bytes[offset as usize..(offset + length) as usize].to_vec())
        })
    }

    /// Reads `n` bytes at `offset` through `ahead` and checks them.
    fn read(&self, ahead: &impl Source, offset: u64, n: usize) {
        let mut buf = vec![0; n];
        ahead.read_at(offset, &mut buf).expect("read");
        assert_eq!(buf, self.bytes[offset as usize..offset as usize + n]);
    }

    fn count(&self) -> usize {
        self.fetches.borrow().len()
    }
}

#[test]
fn small_reads_share_blocks_and_large_ones_go_straight() {
    let file = File::new(3 * BLOCK + 10);
    let ahead = file.ahead();
    file.read(&ahead, 8, 100);
    file.read(&ahead, 500, 100);
    assert_eq!(file.count(), 1, "one block for both");
    file.read(&ahead, BLOCK - 4, 8);
    assert_eq!(file.count(), 2, "across a block edge");
    file.read(&ahead, 3 * BLOCK, 10);
    file.read(&ahead, 0, BLOCK as usize);
    assert_eq!(file.count(), 4, "the short last block, then a large read");
}

#[test]
fn blocks_missed_in_a_row_are_fetched_together() {
    let file = File::new(100 * BLOCK);
    let ahead = file.ahead();
    // A walk through 40 blocks: spans of 1, 2, 4, 8, 16, then the rest.
    for b in 0..40 {
        file.read(&ahead, b * BLOCK + 7, 100);
    }
    assert_eq!(file.count(), 6, "sequential misses grow the fetch");
}

#[test]
fn isolated_misses_fetch_pages() {
    let file = File::new(100 * BLOCK);
    let ahead = file.ahead();
    file.read(&ahead, 7, 100);
    // Reads three blocks apart: a page each, not a block.
    for b in (10..40).step_by(3) {
        file.read(&ahead, b * BLOCK + 50, 100);
    }
    let fetches = file.fetches.borrow().clone();
    assert_eq!(fetches.len(), 11);
    assert!(
        fetches[1..]
            .iter()
            .all(|&(o, n)| n == PAGE && o % PAGE == 0),
        "{fetches:?}"
    );
    // A read across two pages of one block fetches both at once; a read in a kept page
    // fetches nothing.
    file.read(&ahead, 50 * BLOCK + PAGE - 10, 100);
    file.read(&ahead, 50 * BLOCK + PAGE + 20, 50);
    assert_eq!(file.fetches.borrow().last(), Some(&(50 * BLOCK, 2 * PAGE)));
    assert_eq!(file.count(), 12);
}

#[test]
fn a_miss_next_to_the_last_one_fetches_blocks_again() {
    let file = File::new(100 * BLOCK);
    let ahead = file.ahead();
    file.read(&ahead, 7, 100);
    file.read(&ahead, 20 * BLOCK, 100);
    assert_eq!(file.fetches.borrow()[1], (20 * BLOCK, PAGE), "far: a page");
    // The same block, past the kept page: misses close together read a block, then grow.
    file.read(&ahead, 20 * BLOCK + 3 * PAGE, 100);
    file.read(&ahead, 21 * BLOCK, 100);
    let fetches = file.fetches.borrow().clone();
    assert_eq!(fetches[2], (20 * BLOCK, BLOCK), "near: a block");
    assert_eq!(fetches[3], (21 * BLOCK, 2 * BLOCK), "then a growing run");
}

#[test]
fn overflow_and_past_eof_fail_without_fetching() {
    let file = File::new(1024);
    let ahead = file.ahead();
    let mut buf = [0u8; 16];

    let overflow = ahead.read_at(u64::MAX, &mut buf).unwrap_err();
    assert!(
        matches!(&overflow, hdf5_pure::FormatError::Source(msg) if msg == "Read past the end of the file"),
        "unexpected error: {overflow:?}"
    );
    let past_eof = ahead.read_at(1020, &mut buf).unwrap_err();
    assert!(
        matches!(&past_eof, hdf5_pure::FormatError::Source(msg) if msg == "Read past the end of the file"),
        "unexpected error: {past_eof:?}"
    );
    assert_eq!(file.count(), 0);
}

#[test]
fn short_read_errors_without_poisoning_cache() {
    let calls = std::cell::Cell::new(0usize);
    let ahead = ReadAhead::new(1024, |offset, length| {
        let n = calls.get();
        calls.set(n + 1);
        if n == 0 {
            Ok(vec![1u8; (length as usize).saturating_sub(10)])
        } else {
            Ok((offset..offset + length).map(|i| (i % 251) as u8).collect())
        }
    });
    let mut buf = [0u8; 16];
    let err = ahead.read_at(0, &mut buf).unwrap_err();
    assert!(
        matches!(&err, hdf5_pure::FormatError::Source(msg) if msg == "Short read"),
        "unexpected error: {err:?}"
    );
    ahead.read_at(0, &mut buf).expect("retry succeeds");
    assert_eq!(buf, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
    assert_eq!(calls.get(), 2);
}
