//! Shards an Icechunk repository never wrote read as the fill value on the desktop:
//! zarrs reads a shard's index by a partial read, which `zarrs_icechunk` before 0.7.1
//! failed for a missing key (SoilGrids skips all-NaN shards).

use std::sync::Arc;

use zarrs::array::ArraySubset;
use zarrs::array::{ArrayBuilder, DataType, FillValue, codec::ShardingCodecBuilder};
use zarrs::metadata::v3::MetadataV3;
use zarrs::storage::storage_adapter::async_to_sync::AsyncToSyncStorageAdapter;
use zarrs_icechunk::AsyncIcechunkStore;

use super::build_sync_icechunk_store;
use crate::utils::executor::{TokioBlockOn, get_shared_tokio_rt};

/// A 4 x 4 `float32` array `/v` in shards of 2 x 2 (inner chunks 1 x 1), NaN fill,
/// with only shard (0, 0) written, committed to a new repository at `dir`.
fn repo_with_one_shard(dir: &std::path::Path) {
    let rt = get_shared_tokio_rt();
    let store = rt.block_on(async {
        let storage = icechunk::new_local_filesystem_storage(dir)
            .await
            .expect("storage");
        let repo = icechunk::Repository::create(storage)
            .execute()
            .await
            .expect("repo");
        let session = repo.writable_session("main").await.expect("session");
        Arc::new(AsyncIcechunkStore::new(session))
    });
    let sync = Arc::new(AsyncToSyncStorageAdapter::new(
        store.clone(),
        TokioBlockOn(rt.clone()),
    ));
    let f32_dt = DataType::from_metadata(&MetadataV3::new("float32")).expect("float32");
    let inner = vec![std::num::NonZeroU64::new(1).expect("1"); 2];
    let sharding = ShardingCodecBuilder::new(inner, &f32_dt).build_arc();
    let mut builder = ArrayBuilder::new(vec![4, 4], vec![2, 2], f32_dt, FillValue::from(f32::NAN));
    builder.array_to_bytes_codec(sharding);
    let array = builder.build(sync, "/v").expect("array");
    array.store_metadata().expect("metadata");
    array
        .store_chunk(&[0, 0], &[1.0f32, 2.0, 3.0, 4.0])
        .expect("shard (0, 0)");
    rt.block_on(async {
        let session = store.session();
        let mut session = session.write().await;
        session.commit("one shard").execute().await.expect("commit");
    });
}

#[test]
fn a_shard_never_written_reads_as_the_fill_value() {
    let dir = std::env::temp_dir().join(format!(
        "octant_missing_shard_{}.icechunk",
        std::process::id()
    ));
    std::fs::remove_dir_all(&dir).ok();
    repo_with_one_shard(&dir);
    let location = dir.to_str().expect("path");
    let store = build_sync_icechunk_store(location).expect("open");
    let array = zarrs::array::Array::open(store, "/v").expect("open /v");
    // One inner chunk of the missing shard (1, 1): a partial read of its index.
    let inside = ArraySubset::new_with_ranges(&[3..4, 2..3]);
    let missing: Vec<f32> = array.retrieve_array_subset(&inside).expect("missing shard");
    assert_eq!(missing.len(), 1);
    assert!(missing[0].is_nan(), "{missing:?}");
    let written: Vec<f32> = array
        .retrieve_array_subset(&ArraySubset::new_with_ranges(&[0..2, 0..2]))
        .expect("written shard");
    assert_eq!(written, [1.0, 2.0, 3.0, 4.0]);
    super::release(location);
    std::fs::remove_dir_all(&dir).ok();
}
