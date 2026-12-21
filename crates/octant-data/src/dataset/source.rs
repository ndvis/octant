//! User-facing description of a data source.
//!
//! This is intentionally independent of the backend implementation.
//! The UI chooses a DataSource before choosing variables.

use crate::Format;

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct DataSource {
    pub id: String,
    pub format: Format,
    pub uri: String,
    pub display_name: String,
}

impl DataSource {
    /// A source of `format` at `uri`; an `icechunk+` address read as Zarr is
    /// an Icechunk repository.
    pub fn new(
        id: impl Into<String>,
        format: Format,
        uri: impl Into<String>,
        display_name: impl Into<String>,
    ) -> Self {
        let uri = uri.into();
        Self {
            id: id.into(),
            format: format.at(&uri),
            uri,
            display_name: display_name.into(),
        }
    }

    /// Whether the browser can read this source: generated data or a remote /
    /// picked-file address ([`crate::is_remote_uri`]), not a typed desktop path.
    pub fn reads_in_browser(&self) -> bool {
        matches!(self.format, Format::Procedural(_)) || crate::is_remote_uri(&self.uri)
    }
}
