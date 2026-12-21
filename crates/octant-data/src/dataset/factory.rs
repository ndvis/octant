//! Constructs the appropriate backend for a DataSource.

use std::sync::Arc;

use super::{handle::StoreHandle, source::DataSource};
use crate::Format;
use crate::blocks::{BlockStore, BlockStoreError};

use crate::backends::{array_file::ArrayFileBlockStore, procedural::ProceduralBlockStore};
#[cfg(not(target_arch = "wasm32"))]
use crate::backends::{
    geotiff::GeoTiffBlockStore, icechunk::IcechunkBlockStore, las::LasBlockStore,
    zarr::ZarrBlockStore,
};

pub struct SourceFactory;

impl SourceFactory {
    pub fn open(requested: DataSource) -> Result<StoreHandle, BlockStoreError> {
        let source = reachable(&requested)?;
        let uri = &source.uri;
        let backend: Arc<dyn BlockStore> = match source.format {
            // A desktop path, which the browser cannot read: its store says so.
            #[cfg(target_arch = "wasm32")]
            Format::Zarr | Format::Icechunk | Format::GeoTiff if !source.reads_in_browser() => {
                crate::backends::WasmZarrBlockStore::open_local_notice(uri)
            }

            #[cfg(not(target_arch = "wasm32"))]
            Format::Zarr if crate::is_remote_uri(uri) => {
                Arc::new(ZarrBlockStore::open_remote(uri)?)
            }
            #[cfg(not(target_arch = "wasm32"))]
            Format::Zarr => Arc::new(ZarrBlockStore::open_local(uri)?),
            #[cfg(target_arch = "wasm32")]
            Format::Zarr => crate::backends::WasmZarrBlockStore::get_or_create(uri),

            #[cfg(not(target_arch = "wasm32"))]
            Format::Icechunk => Arc::new(IcechunkBlockStore::open(uri)?),
            #[cfg(target_arch = "wasm32")]
            Format::Icechunk => {
                crate::backends::icechunk::wasm::WasmIcechunkBlockStore::get_or_create(uri)
            }

            Format::Procedural(_) => Arc::new(ProceduralBlockStore::open(uri)?),

            // Single-file N-D array formats (NetCDF, HDF5, MATLAB v7.3, GRIB2).
            Format::NetCdf | Format::Grib => Arc::new(ArrayFileBlockStore::open_local(uri)?),

            #[cfg(not(target_arch = "wasm32"))]
            Format::GeoTiff => Arc::new(GeoTiffBlockStore::open(uri)?),
            #[cfg(target_arch = "wasm32")]
            Format::GeoTiff => crate::backends::geotiff::WasmGeoTiffBlockStore::get_or_create(uri),

            #[cfg(not(target_arch = "wasm32"))]
            Format::Las => Arc::new(LasBlockStore::open(uri)?),
            #[cfg(target_arch = "wasm32")]
            Format::Las => Arc::new(crate::backends::las::wasm::WasmLasBlockStore::open(uri)?),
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
        let opened = DataSource::new(&source.id, source.format, address, &source.display_name);
        Ok(opened)
    }
}
