//! Consolidated metadata for Zarr stores that have none, built by walking
//! their folders. The web's Zarr reader lists nothing (a plain HTTP server
//! cannot be listed), so it opens only stores whose variables a consolidated
//! document names; a store that can be listed (a local folder,
//! `consolidate.rs`, or a server that lists folders, `zarr::wasm::listing`)
//! gets the document built: a v2 `.zmetadata`, or a v3 root `zarr.json` with
//! `consolidated_metadata`. Only group folders are listed; an array's folder
//! holds its chunks.

use super::documents;
use futures::{StreamExt, stream};
use serde_json::{Map, Value};

/// The metadata documents a v3 node's folder holds.
const V3_DOCS: &[&str] = &["zarr.json"];
/// The metadata documents a v2 node's folder may hold.
const V2_DOCS: &[&str] = &[".zarray", ".zgroup", ".zattrs"];
/// Files read, and folders listed, at the same time while walking.
const CONCURRENT_READS: usize = 32;

/// A Zarr store's folders, read and listed.
pub(crate) trait Tree {
    /// The JSON document at `key`, none when absent or unreadable.
    async fn json_at(&self, key: &str) -> Option<Value>;
    /// The names of the folders directly under folder `dir` (`""` the root).
    async fn subfolders(&self, dir: &str) -> Vec<String>;
}

/// A v2 `.zmetadata` of the store in `tree`; none when it is no v2 store,
/// or an OME-Zarr one (its discovery reads it by known paths, so a large
/// plate is never walked).
pub(crate) async fn zmetadata(tree: &impl Tree) -> Option<Vec<u8>> {
    if tree.json_at(".zgroup").await.is_none() && tree.json_at(".zarray").await.is_none() {
        return None;
    }
    if documents::is_ome_root(tree.json_at(".zattrs").await.as_ref()) {
        return None;
    }
    let document = documents::v2_document(metadata_docs(tree, V2_DOCS).await);
    serde_json::to_vec(&document).ok()
}

/// The root `zarr.json` read from `tree`, with the store's nodes added as
/// its consolidated metadata when it needs them
/// (`documents::v3_needs_consolidation`).
pub(crate) async fn v3_root(tree: &impl Tree, bytes: Vec<u8>) -> Vec<u8> {
    let Ok(mut root) = serde_json::from_slice::<Value>(&bytes) else {
        return bytes;
    };
    if !documents::v3_needs_consolidation(&root) {
        return bytes;
    }
    documents::consolidate_v3(&mut root, metadata_docs(tree, V3_DOCS).await);
    serde_json::to_vec(&root).unwrap_or(bytes)
}

/// Every node's metadata documents (`names`, the store's format's) by key,
/// from the root down through its groups, a level of folders at a time.
async fn metadata_docs(tree: &impl Tree, names: &[&str]) -> Map<String, Value> {
    let mut docs = Map::new();
    let mut level = vec![String::new()];
    while !level.is_empty() {
        let keys = level
            .iter()
            .flat_map(|dir| names.iter().map(move |n| key_in(dir, n)));
        let found: Vec<(String, Option<Value>)> = stream::iter(keys)
            .map(|key| async move {
                let doc = tree.json_at(&key).await;
                (key, doc)
            })
            .buffered(CONCURRENT_READS)
            .collect()
            .await;
        let groups: Vec<String> = found
            .iter()
            .filter_map(|(key, doc)| documents::group_of(key, doc.as_ref()?))
            .collect();
        docs.extend(found.into_iter().filter_map(|(key, doc)| Some((key, doc?))));
        level = stream::iter(groups)
            .map(|dir| async move {
                let names = tree.subfolders(&dir).await;
                names
                    .into_iter()
                    .map(|n| key_in(&dir, &n))
                    .collect::<Vec<_>>()
            })
            .buffered(CONCURRENT_READS)
            .concat()
            .await;
    }
    docs
}

/// `name` in folder `dir` (`""` the root).
pub(crate) fn key_in(dir: &str, name: &str) -> String {
    match dir {
        "" => name.to_owned(),
        _ => format!("{dir}/{name}"),
    }
}
