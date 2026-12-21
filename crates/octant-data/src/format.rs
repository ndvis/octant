//! The data formats Octant reads, one variant each. Whether a source is local
//! or remote comes from its address ([`is_remote_uri`]), never its format.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Format {
    Zarr,
    Icechunk,
    /// GeoTIFF and Cloud-Optimized GeoTIFF.
    GeoTiff,
    /// NetCDF, HDF5 and MATLAB v7.3 files.
    NetCdf,
    /// GRIB2 files, read through the NetCDF backend's reader seam.
    Grib,
    /// LiDAR point clouds (`.las`, `.laz`, `.copc.laz`).
    Las,
    /// Generated data (`procedural://`).
    Procedural(ProceduralKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ProceduralKind {
    /// `procedural://volume4d`: the 4D known-truth volume.
    Volume4D,
    /// Every other `procedural://` source.
    Random,
}

/// Addresses read over the network; the browser's picked files and folders
/// (`local://`) read like them.
const REMOTE_SCHEMES: [&str; 9] = [
    "http://",
    "https://",
    "s3://",
    "gs://",
    "az://",
    "vcc://",
    "icechunk+",
    // On a host over SSH, served by `octant-serve`: read as over HTTP.
    "ssh://",
    crate::backends::local::SCHEME,
];

/// Whether `uri` is read over the network (or, in the browser, from a picked
/// file), rather than from a desktop path.
pub fn is_remote_uri(uri: &str) -> bool {
    let uri = uri.trim();
    (REMOTE_SCHEMES.iter()).any(|s| {
        uri.get(..s.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(s))
    })
}

impl Format {
    /// The id of the dataset `target` opened as this format.
    pub fn source_id(self, target: &str) -> String {
        format!("{:?}:{target}", self.at(target))
    }

    /// The format to open `target` as: the one chosen (`explicit`), else the
    /// one its address names; `None` when neither says.
    pub fn resolve(explicit: Option<Format>, target: &str) -> Option<Format> {
        let format = explicit.or_else(|| crate::utils::infer_format(target).ok())?;
        Some(format.at(target))
    }

    /// This format as `uri` reads it: an `icechunk+` address read as Zarr is
    /// an Icechunk repository.
    pub fn at(self, uri: &str) -> Format {
        let icechunk = crate::utils::remote::strip_scheme(uri, "icechunk+").is_some();
        if self == Format::Zarr && icechunk {
            Format::Icechunk
        } else {
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Format, ProceduralKind, is_remote_uri};

    #[test]
    fn the_address_says_whether_a_source_is_remote() {
        for remote in [
            "https://x/a.zarr",
            "HTTP://x/a.zarr",
            " s3://b/a.zarr",
            "gs://b/a",
            "az://c/a",
            "vcc://c/k",
            "icechunk+s3://b/r",
            "ssh://host/data.zarr",
            "local://1/a.zarr",
        ] {
            assert!(is_remote_uri(remote), "{remote}");
        }
        for local in [
            "/data/a.zarr",
            "~/a.nc",
            "zarr:///data/a",
            "procedural://volume4d",
            "",
        ] {
            assert!(!is_remote_uri(local), "{local}");
        }
    }

    #[test]
    fn a_chosen_format_wins_else_the_address_names_one() {
        let resolve = Format::resolve;
        assert_eq!(
            resolve(Some(Format::GeoTiff), "https://x/get?id=4"),
            Some(Format::GeoTiff)
        );
        assert_eq!(resolve(Some(Format::Grib), "/d/a.nc"), Some(Format::Grib));
        assert_eq!(
            resolve(Some(Format::Zarr), "icechunk+s3://b/r"),
            Some(Format::Icechunk)
        );
        assert_eq!(resolve(None, "/d/a.las"), Some(Format::Las));
        assert_eq!(resolve(None, "s3://b/r_icechunk"), Some(Format::Icechunk));
        assert_eq!(resolve(None, "https://x/get?id=4"), Some(Format::Zarr));
        assert_eq!(resolve(None, "notes.csv"), None);
        assert_eq!(
            resolve(None, "procedural://volume4d"),
            Some(Format::Procedural(ProceduralKind::Volume4D))
        );
        assert_eq!(
            Format::Zarr.source_id("icechunk+s3://b/r"),
            "Icechunk:icechunk+s3://b/r"
        );
    }
}
