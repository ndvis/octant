//! Data store kinds and URI target inference for Octant.

#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub enum StoreKind {
    RemoteZarr,
    LocalZarr,
    RemoteIcechunk,
    LocalIcechunk,
    RemoteGeoTiff,
    LocalGeoTiff,
    NetCdf,
    Grib,
    Las,
    ProceduralVolume4D,
    ProceduralRandom,
}

impl StoreKind {
    /// Whether this kind reads GeoTIFF files.
    pub fn is_geotiff(self) -> bool {
        matches!(self, StoreKind::LocalGeoTiff | StoreKind::RemoteGeoTiff)
    }

    pub fn to_data_source_kind(self) -> crate::DataSourceKind {
        match self {
            StoreKind::RemoteZarr => crate::DataSourceKind::RemoteZarr,
            StoreKind::LocalZarr => crate::DataSourceKind::LocalZarr,
            StoreKind::RemoteIcechunk => crate::DataSourceKind::RemoteIcechunk,
            StoreKind::LocalIcechunk => crate::DataSourceKind::LocalIcechunk,
            StoreKind::RemoteGeoTiff => crate::DataSourceKind::RemoteGeoTiff,
            StoreKind::LocalGeoTiff => crate::DataSourceKind::LocalGeoTiff,
            StoreKind::NetCdf => crate::DataSourceKind::NetCdf,
            StoreKind::Grib => crate::DataSourceKind::Grib,
            StoreKind::Las => crate::DataSourceKind::Las,
            StoreKind::ProceduralVolume4D | StoreKind::ProceduralRandom => {
                crate::DataSourceKind::Procedural
            }
        }
    }

    pub fn from_data_source_kind(kind: &crate::DataSourceKind) -> Self {
        match kind {
            crate::DataSourceKind::RemoteZarr => StoreKind::RemoteZarr,
            crate::DataSourceKind::LocalZarr => StoreKind::LocalZarr,
            crate::DataSourceKind::RemoteIcechunk => StoreKind::RemoteIcechunk,
            crate::DataSourceKind::LocalIcechunk => StoreKind::LocalIcechunk,
            crate::DataSourceKind::RemoteGeoTiff => StoreKind::RemoteGeoTiff,
            crate::DataSourceKind::LocalGeoTiff => StoreKind::LocalGeoTiff,
            crate::DataSourceKind::NetCdf => StoreKind::NetCdf,
            crate::DataSourceKind::Grib => StoreKind::Grib,
            crate::DataSourceKind::Las => StoreKind::Las,
            crate::DataSourceKind::Procedural => StoreKind::ProceduralVolume4D,
        }
    }

    pub fn make_source_id(kind: StoreKind, target: &str) -> String {
        format!("{:?}:{}", kind, target)
    }

    /// Resolves the effective store kind from an optional explicit UI selection,
    /// an inferred target kind, and the current active store kind.
    /// Automatically upgrades generic Zarr selections if the target specifically matches Icechunk or NetCDF.
    pub fn resolve_with_inferred(
        explicit: Option<StoreKind>,
        target: &str,
        current: StoreKind,
    ) -> StoreKind {
        let inferred = crate::utils::infer_store_kind_from_target(target).ok();
        match (explicit, inferred) {
            (Some(kind), Some(inf)) => {
                if (kind == StoreKind::RemoteZarr && inf == StoreKind::RemoteIcechunk)
                    || (kind == StoreKind::RemoteZarr && inf == StoreKind::RemoteGeoTiff)
                    || (kind == StoreKind::RemoteZarr && inf == StoreKind::LocalGeoTiff)
                    || (kind == StoreKind::RemoteZarr && inf == StoreKind::NetCdf)
                    || (kind == StoreKind::RemoteZarr && inf == StoreKind::Grib)
                    || (kind == StoreKind::LocalZarr && inf == StoreKind::Grib)
                    || (kind == StoreKind::RemoteZarr && inf == StoreKind::Las)
                    || (kind == StoreKind::LocalZarr && inf == StoreKind::Las)
                    || (kind == StoreKind::LocalZarr && inf == StoreKind::LocalIcechunk)
                    || (kind == StoreKind::LocalZarr && inf == StoreKind::NetCdf)
                    || (kind == StoreKind::LocalZarr && inf == StoreKind::LocalGeoTiff)
                    || (kind == StoreKind::LocalZarr && inf == StoreKind::RemoteGeoTiff)
                {
                    inf
                } else {
                    kind
                }
            }
            (Some(kind), None) => kind,
            (None, Some(inf)) => inf,
            (None, None) => current,
        }
    }
}
