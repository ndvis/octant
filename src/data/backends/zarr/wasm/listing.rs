//! Zarr stores on a server that lists its folders, walked by `local::walk`
//! when they have no consolidated metadata. A folder's URL with
//! [`LIST_QUERY`] answers its entries as a JSON array of
//! `{ "name", "is_dir", "size" }` (the VS Code extension's server, later
//! `octant-serve`); other servers answer something else, and the walk finds
//! nothing.

use crate::data::backends::http::fetch_url_bytes;
use crate::data::backends::local::walk::{Tree, key_in};
use serde::Deserialize;
use serde_json::Value;

/// The query asking a folder's URL for its entries.
pub const LIST_QUERY: &str = "octant=list";

/// The store at a base URL (no trailing slash).
pub struct Listed<'a>(pub &'a str);

#[derive(Deserialize)]
struct Entry {
    name: String,
    is_dir: bool,
}

impl Tree for Listed<'_> {
    async fn json_at(&self, key: &str) -> Option<Value> {
        let bytes = fetch_url_bytes(&format!("{}/{key}", self.0)).await.ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    async fn subfolders(&self, dir: &str) -> Vec<String> {
        let url = format!("{}/{}?{LIST_QUERY}", self.0, key_in(dir, ""));
        let Ok(bytes) = fetch_url_bytes(&url).await else {
            return Vec::new();
        };
        let Ok(entries) = serde_json::from_slice::<Vec<Entry>>(&bytes) else {
            return Vec::new();
        };
        entries
            .into_iter()
            .filter(|e| e.is_dir)
            .map(|e| e.name)
            .collect()
    }
}
