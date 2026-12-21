//! How the browser reads each format: every operation one exhaustive `match`
//! over [`Format`], so a new format compiles only once every operation handles
//! it. A typed desktop path, which the browser cannot read
//! (`DataSource::reads_in_browser`), reads through its store, which says so.

#[cfg(target_arch = "wasm32")]
pub use ops::{inspect, load_block, load_coordinates};

#[cfg(target_arch = "wasm32")]
mod ops {
    use std::collections::HashMap;

    use crate::Format;
    use crate::backends::geotiff::WasmGeoTiffBlockStore;
    use crate::backends::icechunk::wasm::{WasmIcechunkBlockStore, inspect_wasm_remote_icechunk};
    use crate::backends::zarr::wasm::chunk_source::{self, load_variable_coordinates};
    use crate::backends::zarr::{WasmZarrBlockStore, inspect_wasm_remote_zarr};
    use crate::blocks::{BlockRequest, BlockStoreError, ProgressCallback};
    use crate::dataset::StoreHandle;
    use crate::octant_block::OctantBlock;
    use crate::{CoordValues, DataSource, DatasetMetadata, VariableInfo};

    /// Reads `source`'s metadata into its store's registry, as both the page (opening a
    /// dataset) and a data worker (opening the store for its loads) do; `None` for
    /// stores whose `StoreHandle::inspect` reads it.
    pub async fn inspect(source: &DataSource) -> Option<Result<DatasetMetadata, String>> {
        let uri = &source.uri;
        if !source.reads_in_browser() {
            return None;
        }
        Some(match source.format {
            Format::Zarr => inspect_wasm_remote_zarr(uri).await,
            Format::Icechunk => inspect_wasm_remote_icechunk(uri).await,
            Format::GeoTiff => {
                crate::backends::geotiff::wasm::inspect_wasm_remote_geotiff(uri).await
            }
            // Only workers open single-file array and LiDAR formats (`worker::host::open`):
            // no call here keeps `hdf5-pure`, `gribberish`, and `las` out of the page's `.wasm`.
            Format::NetCdf | Format::Grib | Format::Las => crate::worker::inspect(source).await,
            Format::Procedural(_) => return None,
        })
    }

    /// Loads one block: Zarr and Icechunk fetch its chunks and decode them, GeoTIFF reads
    /// its tiles by range, the others read synchronously.
    pub async fn load_block(
        request: &BlockRequest,
        on_progress: ProgressCallback<'_>,
    ) -> Result<OctantBlock, BlockStoreError> {
        let source = request.store.source();
        let uri = &source.uri;
        if !source.reads_in_browser() {
            return request.store.fetch(&request.slice);
        }
        match source.format {
            Format::Zarr => {
                chunk_source::load_block(
                    &*WasmZarrBlockStore::get_or_create(uri),
                    request,
                    on_progress,
                )
                .await
            }
            Format::Icechunk => {
                let store = WasmIcechunkBlockStore::get_or_create(uri);
                chunk_source::load_block(&*store, request, on_progress).await
            }
            Format::GeoTiff => {
                let store = WasmGeoTiffBlockStore::get_or_create(uri).open().await?;
                store.fetch_async(&request.slice).await
            }
            Format::NetCdf | Format::Grib | Format::Las | Format::Procedural(_) => {
                request.store.fetch(&request.slice)
            }
        }
    }

    /// The coordinates of `variable`'s dimensions: Zarr and Icechunk fetch their arrays
    /// first, the others read them from their store.
    pub async fn load_coordinates(
        store: &StoreHandle,
        variable: &VariableInfo,
    ) -> Result<HashMap<String, CoordValues>, String> {
        let source = store.source();
        let uri = &source.uri;
        if !source.reads_in_browser() {
            return store
                .variable_coordinates(variable)
                .map_err(|e| e.to_string());
        }
        match source.format {
            Format::Zarr => Ok(load_variable_coordinates(
                &*WasmZarrBlockStore::get_or_create(uri),
                variable,
            )
            .await),
            Format::Icechunk => {
                let source = WasmIcechunkBlockStore::get_or_create(uri);
                Ok(load_variable_coordinates(&*source, variable).await)
            }
            Format::GeoTiff
            | Format::NetCdf
            | Format::Grib
            | Format::Las
            | Format::Procedural(_) => store
                .variable_coordinates(variable)
                .map_err(|e| e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{DataSource, Format, ProceduralKind};

    #[test]
    fn the_browser_reads_all_but_desktop_paths_to_stores() {
        let reads =
            |format, uri: &str| DataSource::new("id", format, uri, "name").reads_in_browser();
        assert!(reads(Format::Zarr, "https://x/a.zarr"));
        assert!(reads(Format::Zarr, "local://1/a.zarr"));
        assert!(reads(Format::Icechunk, "local://2/repo"));
        assert!(reads(Format::GeoTiff, "local://3/a.tif"));
        assert!(reads(Format::NetCdf, "https://x/a.nc"));
        assert!(reads(Format::Grib, "local://4/a.grib2"));
        assert!(reads(Format::Las, "local://5/a.copc.laz"));
        assert!(reads(
            Format::Procedural(ProceduralKind::Volume4D),
            "procedural://volume4d"
        ));
        for format in [
            Format::Zarr,
            Format::Icechunk,
            Format::GeoTiff,
            Format::NetCdf,
            Format::Grib,
            Format::Las,
        ] {
            assert!(!reads(format, "/home/a"), "{format:?}");
        }
    }

    #[test]
    fn an_icechunk_address_opened_as_zarr_is_icechunk() {
        let source = DataSource::new("id", Format::Zarr, "icechunk+s3://b/r", "name");
        assert_eq!(source.format, Format::Icechunk);
    }
}
