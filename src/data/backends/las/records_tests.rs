//! Tests for the LAS record cache's eviction.

use std::sync::Arc;

use super::{Key, RecordCache, Value};

fn bytes(n: usize) -> Value {
    Value::Bytes(Arc::from(vec![0u8; n]))
}

#[test]
fn record_cache_drops_least_recently_used_past_its_limit() {
    let mut cache = RecordCache::default();
    cache.set_limit(10);
    cache.insert(Key::Stored(1), bytes(4));
    cache.insert(Key::Stored(2), bytes(4));
    assert!(cache.get(Key::Stored(1)).is_some()); // 1 is now the most recent
    cache.insert(Key::Stored(3), bytes(4));
    assert_eq!(cache.bytes(), 8);
    assert!(cache.get(Key::Stored(2)).is_none());
    assert!(cache.get(Key::Stored(1)).is_some());
    assert!(cache.get(Key::Stored(3)).is_some());
}

#[test]
fn record_cache_keeps_columns_a_loaded_batch_holds() {
    let mut cache = RecordCache::default();
    cache.set_limit(16);
    let held: Arc<[f32]> = Arc::from(vec![0.0f32; 4]); // 16 bytes, still shown
    cache.insert(
        Key::Positions(1),
        Value::Positions(held.clone(), ([0.0; 3], [0.0; 3])),
    );
    cache.insert(Key::Stored(2), bytes(8));
    // Over the limit: the stored bytes go, the held positions stay (dropping them frees nothing).
    assert_eq!(cache.bytes(), 16);
    assert!(cache.get(Key::Stored(2)).is_none());
    assert!(cache.get(Key::Positions(1)).is_some());
    // Once the batch lets go, they are dropped at the next trim.
    drop(held);
    cache.set_limit(0);
    assert_eq!(cache.bytes(), 0);
}

/// Counts the chunk reads (`read_direct`) that reach the file.
struct CountingSource {
    inner: super::super::test_files::MemSource,
    chunk_reads: std::sync::atomic::AtomicUsize,
}

impl hdf5_pure::Source for CountingSource {
    fn len(&self) -> u64 {
        hdf5_pure::Source::len(&self.inner)
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), hdf5_pure::FormatError> {
        hdf5_pure::Source::read_at(&self.inner, offset, buf)
    }
}

impl crate::data::backends::netcdf::pure::read_ahead::RangeSource for CountingSource {
    fn read_direct(&self, offset: u64, buf: &mut [u8]) -> Result<(), hdf5_pure::FormatError> {
        self.chunk_reads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        hdf5_pure::Source::read_at(&self.inner, offset, buf)
    }
}

#[test]
fn a_chunk_is_read_from_the_file_once() {
    use crate::data::points::PointBatchSource;

    let source = Arc::new(CountingSource {
        inner: super::super::test_files::MemSource(super::super::test_files::tiny_las12_format3()),
        chunk_reads: std::sync::atomic::AtomicUsize::new(0),
    });
    let store =
        crate::data::backends::LasBlockStore::from_source(source.clone(), "tiny12.las").unwrap();
    let batches = store
        .load_initial_batches("Z", Some("Intensity"), 1000)
        .unwrap();
    assert_eq!(batches.len(), 1);
    let refs = [crate::data::points_job::BatchRef::of(&batches[0])];
    let gps = store.reload_color(&refs, "GpsTime").unwrap();
    let class = store.reload_color(&refs, "Classification").unwrap();
    assert_eq!(class[0].1.as_ref(), &[2.0, 5.0, 6.0, 9.0]);
    assert_eq!(gps[0].1.len(), 4);
    let hover = store.inspect_point(&refs[0], 2).unwrap();
    assert_eq!(hover.classification, Some((6, Some("Building".to_owned()))));
    // Opening sampled it, and everything after read memory.
    assert_eq!(
        source
            .chunk_reads
            .load(std::sync::atomic::Ordering::Relaxed),
        1
    );
}
