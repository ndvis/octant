//! Constructs the appropriate backend for a DataSource.

use std::sync::Arc;

use super::{
    handle::StoreHandle,
    source::{DataSource, DataSourceKind},
};
#[cfg(target_arch = "wasm32")]
use crate::data::backends::web::WebFormat;
use crate::data::blocks::{BlockStore, BlockStoreError};

use crate::data::backends::{array_file::ArrayFileBlockStore, procedural::ProceduralBlockStore};
#[cfg(not(target_arch = "wasm32"))]
use crate::data::backends::{
    geotiff::GeoTiffBlockStore, icechunk::IcechunkBlockStore, las::LasBlockStore,
    zarr::ZarrBlockStore,
};

pub struct SourceFactory;

impl SourceFactory {
    pub fn open(requested: DataSource) -> Result<StoreHandle, BlockStoreError> {
        let source = reachable(&requested)?;
        let backend: Arc<dyn BlockStore> = match &source.kind {
            #[cfg(not(target_arch = "wasm32"))]
            DataSourceKind::LocalZarr => Arc::new(ZarrBlockStore::open_local(&source.uri)?),
            // A desktop path, which the browser cannot read: its store says so.
            #[cfg(target_arch = "wasm32")]
            DataSourceKind::LocalZarr
            | DataSourceKind::LocalIcechunk
            | DataSourceKind::LocalGeoTiff => {
                crate::data::backends::WasmZarrBlockStore::open_local_notice(&source.uri)
            }

            #[cfg(not(target_arch = "wasm32"))]
            DataSourceKind::RemoteZarr => Arc::new(ZarrBlockStore::open_remote(&source.uri)?),
            #[cfg(target_arch = "wasm32")]
            DataSourceKind::RemoteZarr if WebFormat::of(&source) == WebFormat::Zarr => {
                crate::data::backends::WasmZarrBlockStore::get_or_create(&source.uri)
            }

            #[cfg(not(target_arch = "wasm32"))]
            DataSourceKind::LocalIcechunk | DataSourceKind::RemoteIcechunk => {
                Arc::new(IcechunkBlockStore::open(&source.uri)?)
            }
            // `icechunk+` addresses opened as Zarr read as Icechunk (`WebFormat::of`).
            #[cfg(target_arch = "wasm32")]
            DataSourceKind::RemoteZarr | DataSourceKind::RemoteIcechunk => {
                crate::data::backends::icechunk::wasm::WasmIcechunkBlockStore::get_or_create(
                    &source.uri,
                )
            }

            DataSourceKind::Procedural => Arc::new(ProceduralBlockStore::open(&source.uri)?),

            // Single-file N-D array formats (NetCDF, HDF5, MATLAB v7.3, GRIB2).
            DataSourceKind::NetCdf | DataSourceKind::Grib => {
                Arc::new(ArrayFileBlockStore::open_local(&source.uri)?)
            }

            #[cfg(not(target_arch = "wasm32"))]
            DataSourceKind::LocalGeoTiff | DataSourceKind::RemoteGeoTiff => {
                Arc::new(GeoTiffBlockStore::open(&source.uri)?)
            }
            #[cfg(target_arch = "wasm32")]
            DataSourceKind::RemoteGeoTiff => {
                crate::data::backends::geotiff::WasmGeoTiffBlockStore::get_or_create(&source.uri)
            }

            #[cfg(not(target_arch = "wasm32"))]
            DataSourceKind::Las => Arc::new(LasBlockStore::open(&source.uri)?),
            #[cfg(target_arch = "wasm32")]
            DataSourceKind::Las => Arc::new(
                crate::data::backends::las::wasm::WasmLasBlockStore::open(&source.uri)?,
            ),
        };

        // The dataset keeps the address it was opened by (`ssh://...`), not the tunnel's.
        Ok(StoreHandle::new(requested, backend))
    }
}

/// The source to read: an `ssh://` address becomes its tunnel's
/// (`utils/remote/tunnel.rs`; connecting when none is up, which blocks), an
/// Icechunk repository's marked `icechunk+` even when its name does not say so.
fn reachable(source: &DataSource) -> Result<DataSource, BlockStoreError> {
    if crate::utils::remote::strip_scheme(&source.uri, "ssh://").is_none() {
        return Ok(source.clone());
    }
    #[cfg(target_arch = "wasm32")]
    return Err("ssh:// addresses open only in desktop Octant".into());
    #[cfg(not(target_arch = "wasm32"))]
    {
        let tunnels = &crate::utils::remote::tunnel::TUNNELS;
        tunnels.watch();
        let address = (tunnels.resolve(&source.uri)).map_err(|e| e.to_string())?;
        let mut opened = source.clone();
        if address.starts_with("icechunk+") && opened.kind == DataSourceKind::RemoteZarr {
            opened.kind = DataSourceKind::RemoteIcechunk;
        }
        opened.uri = address;
        Ok(opened)
    }
}
