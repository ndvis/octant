use super::walk::{Tree, key_in, v3_root, zmetadata};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// A store in memory: documents by key; folders are the keys' parents.
struct Fake {
    docs: BTreeMap<String, Value>,
    listed: RefCell<Vec<String>>,
}

impl Fake {
    fn new(pairs: &[(&str, Value)]) -> Self {
        let docs = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        Self {
            docs,
            listed: RefCell::default(),
        }
    }
}

impl Tree for Fake {
    async fn json_at(&self, key: &str) -> Option<Value> {
        self.docs.get(key).cloned()
    }

    async fn subfolders(&self, dir: &str) -> Vec<String> {
        self.listed.borrow_mut().push(dir.to_owned());
        let prefix = key_in(dir, "");
        let mut names: Vec<String> = self
            .docs
            .keys()
            .filter_map(|k| {
                k.strip_prefix(&prefix)?
                    .split_once('/')
                    .map(|(n, _)| n.to_owned())
            })
            .collect();
        names.dedup();
        names
    }
}

fn run<T>(f: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .map(|rt| rt.block_on(f))
        .unwrap_or_else(|e| panic!("runtime: {e}"))
}

fn v2_array() -> Value {
    json!({ "zarr_format": 2, "shape": [4], "chunks": [4], "dtype": "<f4", "compressor": null,
            "fill_value": 0, "filters": null, "order": "C" })
}

#[test]
fn v2_nested_groups_are_walked_arrays_never_listed() {
    let tree = Fake::new(&[
        (".zgroup", json!({ "zarr_format": 2 })),
        ("t2m/.zarray", v2_array()),
        ("t2m/0.0", json!(null)),
        ("ocean/.zgroup", json!({ "zarr_format": 2 })),
        ("ocean/sst/.zarray", v2_array()),
        ("ocean/sst/.zattrs", json!({ "units": "K" })),
    ]);
    let bytes = run(zmetadata(&tree)).unwrap_or_else(|| panic!("no .zmetadata"));
    let doc: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    let metadata = &doc["metadata"];
    for key in [
        ".zgroup",
        "t2m/.zarray",
        "ocean/.zgroup",
        "ocean/sst/.zarray",
        "ocean/sst/.zattrs",
    ] {
        assert!(metadata.get(key).is_some(), "{key} missing from {metadata}");
    }
    let mut listed = tree.listed.borrow().clone();
    listed.sort();
    assert_eq!(listed, ["", "ocean"], "only group folders are listed");
}

#[test]
fn v2_none_for_v3_or_ome_stores() {
    let v3 = Fake::new(&[(
        "zarr.json",
        json!({ "zarr_format": 3, "node_type": "group" }),
    )]);
    assert!(run(zmetadata(&v3)).is_none());
    let ome = Fake::new(&[
        (".zgroup", json!({ "zarr_format": 2 })),
        (
            ".zattrs",
            json!({ "multiscales": [{ "version": "0.4", "datasets": [{ "path": "0" }] }] }),
        ),
    ]);
    assert!(
        run(zmetadata(&ome)).is_none(),
        "OME-Zarr roots are never walked"
    );
}

#[test]
fn v3_root_gains_consolidated_metadata() {
    let group = json!({ "zarr_format": 3, "node_type": "group", "attributes": {} });
    let array = json!({ "zarr_format": 3, "node_type": "array", "shape": [4] });
    let tree = Fake::new(&[
        ("zarr.json", group.clone()),
        ("a/zarr.json", array.clone()),
        ("g/zarr.json", group.clone()),
        ("g/b/zarr.json", array),
    ]);
    let root = serde_json::to_vec(&group).unwrap_or_default();
    let out: Value = serde_json::from_slice(&run(v3_root(&tree, root))).unwrap_or_default();
    let nodes = &out["consolidated_metadata"]["metadata"];
    for key in ["a", "g", "g/b"] {
        assert!(nodes.get(key).is_some(), "{key} missing from {out}");
    }
}

#[test]
fn v3_root_already_consolidated_is_unchanged() {
    let root = json!({ "zarr_format": 3, "node_type": "group",
                       "consolidated_metadata": { "kind": "inline", "must_understand": false, "metadata": {} } });
    let bytes = serde_json::to_vec(&root).unwrap_or_default();
    let tree = Fake::new(&[]);
    assert_eq!(run(v3_root(&tree, bytes.clone())), bytes);
    assert!(tree.listed.borrow().is_empty());
}
