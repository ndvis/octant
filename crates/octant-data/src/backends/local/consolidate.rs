//! The local folders' side of `walk.rs`: a picked or dropped Zarr folder,
//! read and listed through the browser's file APIs, so a store without
//! consolidated metadata is served one (`read.rs`).

use super::path;
use super::read::{Missing, blob_bytes, call, file_in, handle_dir, with_callbacks};
use super::registry::Source;
use super::walk::Tree;
use js_sys::{Array, Function, Reflect};
use serde_json::Value;
use wasm_bindgen::{JsCast, JsValue};

impl Tree for Source {
    async fn json_at(&self, key: &str) -> Option<Value> {
        let file = match file_in(self, key).await {
            Ok(file) => file,
            Err(Missing::NotFound) => return None,
            Err(Missing::Failed(e)) => {
                log::warn!("Could not read local '{key}': {e}");
                return None;
            }
        };
        serde_json::from_slice(&blob_bytes(&file).await.ok()?).ok()
    }

    async fn subfolders(&self, dir: &str) -> Vec<String> {
        let listed = match self {
            Source::Listed(files) => {
                let keys = files.keys().map(String::as_str);
                return path::subfolders(keys, dir)
                    .into_iter()
                    .map(str::to_owned)
                    .collect();
            }
            Source::Handle(root) => handle_subfolders(root, dir).await,
            Source::Entry(root) => entry_subfolders(root, dir).await,
            Source::File(_) => return Vec::new(),
        };
        listed.unwrap_or_else(|e| {
            log::warn!("Could not list local folder '{dir}': {e:?}");
            Vec::new()
        })
    }
}

/// Subfolders through a `FileSystemDirectoryHandle`'s `values()` iterator.
async fn handle_subfolders(root: &JsValue, dir: &str) -> Result<Vec<String>, JsValue> {
    let parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    let folder = handle_dir(root, &parts).await?;
    let values: Function = Reflect::get(&folder, &"values".into())?.dyn_into()?;
    let entries = values.call0(&folder)?;
    let mut names = Vec::new();
    loop {
        let step = call(&entries, "next", &Array::new()).await?;
        if Reflect::get(&step, &"done".into())?.as_bool() == Some(true) {
            return Ok(names);
        }
        let handle = Reflect::get(&step, &"value".into())?;
        let kind = Reflect::get(&handle, &"kind".into())?.as_string();
        if kind.as_deref() == Some("directory")
            && let Some(name) = Reflect::get(&handle, &"name".into())?.as_string()
        {
            names.push(name);
        }
    }
}

/// Subfolders through a dropped `FileSystemDirectoryEntry`'s reader, which
/// hands entries over in batches until an empty one.
async fn entry_subfolders(root: &JsValue, dir: &str) -> Result<Vec<String>, JsValue> {
    let folder = match dir {
        "" => root.clone(),
        _ => {
            let args = Array::of2(&dir.into(), &js_sys::Object::new());
            with_callbacks(root, "getDirectory", &args).await?
        }
    };
    let create: Function = Reflect::get(&folder, &"createReader".into())?.dyn_into()?;
    let reader = create.call0(&folder)?;
    let mut names = Vec::new();
    loop {
        let batch: Array = with_callbacks(&reader, "readEntries", &Array::new())
            .await?
            .dyn_into()?;
        if batch.length() == 0 {
            return Ok(names);
        }
        for entry in batch.iter() {
            let is_folder = Reflect::get(&entry, &"isDirectory".into())?.as_bool();
            if is_folder == Some(true)
                && let Some(name) = Reflect::get(&entry, &"name".into())?.as_string()
            {
                names.push(name);
            }
        }
    }
}
