//! Path and filesystem utilities.

use std::path::{Path, PathBuf};

use crate::{Format, ProceduralKind};

/// Expands leading `~` or `~/` in path strings to the user's home directory.
pub fn expand_tilde(path: impl AsRef<Path>) -> PathBuf {
    let path_ref = path.as_ref();
    let path_str = path_ref.to_string_lossy();

    if let Some(stripped) = path_str.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            return PathBuf::from(home).join(stripped);
        }
    } else if path_str == "~"
        && let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
    {
        return PathBuf::from(home);
    }

    path_ref.to_path_buf()
}

/// Expands leading `~` or `~/` in path string and returns a String.
pub fn expand_tilde_str(path: &str) -> String {
    expand_tilde(path).to_string_lossy().to_string()
}

const GEOTIFF_EXTS: &[&str] = &[".tif", ".tiff", ".geotif", ".geotiff", ".cog"];
const NETCDF_EXTS: &[&str] = &[
    ".nc", ".nc4", ".cdf", ".netcdf", ".h5", ".hdf5", ".hdf", ".he5", ".mat",
];

const GRIB_EXTS: &[&str] = &[".grib2", ".grb2", ".grib", ".grb"];
const LAS_EXTS: &[&str] = &[".las", ".laz"];

fn has_ext(s: &str, exts: &[&str]) -> bool {
    exts.iter().any(|ext| s.ends_with(ext))
}

/// Whether lowercase `s` names a LAS, LAZ, or COPC file.
pub(crate) fn is_las_name(s: &str) -> bool {
    has_ext(s, LAS_EXTS)
}

/// Whether lowercase `s` names a GRIB file: by its extension, or as NOAA names its GRIB2
/// products, without one (`gfs.t00z.pgrb2.0p25.f000`).
pub(crate) fn is_grib_name(s: &str) -> bool {
    has_ext(s, GRIB_EXTS) || s.contains(".pgrb2")
}

/// The format of the source at `target` (an address, file or folder), or
/// `Err("Type not supported")`; whether it is local comes from the address
/// (`is_remote_uri`).
pub fn infer_format(target: &str) -> Result<Format, &'static str> {
    let trimmed = target.trim();
    let trimmed = trimmed.strip_prefix("file://").unwrap_or(trimmed).trim();
    if trimmed.is_empty() {
        return Err("Type not supported");
    }

    if trimmed == "procedural://volume4d" {
        return Ok(Format::Procedural(ProceduralKind::Volume4D));
    }
    if trimmed.starts_with("procedural://") {
        return Ok(Format::Procedural(ProceduralKind::Random));
    }

    // The browser's local files and folders, by what they hold.
    if trimmed.starts_with(crate::backends::local::SCHEME) {
        return crate::backends::local::format_of(trimmed).ok_or("Type not supported");
    }
    let lower = trimmed.to_lowercase();
    if crate::is_remote_uri(&lower) {
        if lower.starts_with("icechunk+")
            || lower.starts_with("vcc://")
            || lower.contains("icechunk")
        {
            return Ok(Format::Icechunk);
        }
        let path_part = lower.split('?').next().unwrap_or(&lower);
        return Ok(file_format(path_part).unwrap_or(Format::Zarr));
    }

    // Explicit scheme prefixes.
    if trimmed.starts_with("netcdf://") || trimmed.starts_with("hdf5://") {
        return Ok(Format::NetCdf);
    }
    if trimmed.starts_with("icechunk://") {
        return Ok(Format::Icechunk);
    }
    if trimmed.starts_with("zarr://") {
        return Ok(Format::Zarr);
    }

    // A local file or folder.
    let path = std::path::Path::new(trimmed);
    if path.is_dir() {
        if lower.contains("icechunk")
            || path.join("icechunk.json").exists()
            || path.join("snapshots").exists()
            || path.join("manifests").exists()
            || path.join("config.json").exists()
        {
            return Ok(Format::Icechunk);
        }
        return Ok(Format::Zarr);
    }
    if let Some(format) = file_format(&lower) {
        return Ok(format);
    }
    if lower.ends_with(".zarr") || lower.ends_with(".zip") {
        return Ok(Format::Zarr);
    }
    if lower.contains("icechunk") {
        return Ok(Format::Icechunk);
    }

    Err("Type not supported")
}

/// The single-file format lowercase `name` has by its extension.
fn file_format(name: &str) -> Option<Format> {
    if has_ext(name, GEOTIFF_EXTS) {
        Some(Format::GeoTiff)
    } else if has_ext(name, NETCDF_EXTS) {
        Some(Format::NetCdf)
    } else if is_grib_name(name) {
        Some(Format::Grib)
    } else if is_las_name(name) {
        Some(Format::Las)
    } else {
        None
    }
}

/// An iterator over ancestor directory or group paths in a hierarchical dataset.
///
/// Yields progressively shorter parent path slices, concluding with the root group (`""`).
#[derive(Debug, Clone)]
pub struct AncestorPaths<'a> {
    current: Option<&'a str>,
}

impl<'a> AncestorPaths<'a> {
    /// Constructs a new `AncestorPaths` iterator from a dataset or node path.
    #[inline]
    pub fn new(path: &'a str) -> Self {
        let clean = path.trim_matches('/');
        Self {
            current: if clean.is_empty() { None } else { Some(clean) },
        }
    }
}

impl<'a> Iterator for AncestorPaths<'a> {
    type Item = &'a str;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let cur = self.current?;
        if let Some(idx) = cur.rfind('/') {
            let parent = &cur[..idx];
            self.current = Some(parent);
            Some(parent)
        } else {
            self.current = None;
            Some("")
        }
    }
}

/// Helper function to construct a zero-allocation `AncestorPaths` iterator.
#[inline]
pub fn ancestor_paths(path: &str) -> AncestorPaths<'_> {
    AncestorPaths::new(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ancestor_paths() {
        let ancestors: Vec<&str> = ancestor_paths("/atmosphere/model_run_1/temp").collect();
        assert_eq!(ancestors, vec!["atmosphere/model_run_1", "atmosphere", ""]);

        let ancestors_single: Vec<&str> = ancestor_paths("temperature").collect();
        assert_eq!(ancestors_single, vec![""]);

        let ancestors_root: Vec<&str> = ancestor_paths("/").collect();
        assert!(ancestors_root.is_empty());
    }

    #[test]
    fn test_expand_tilde() {
        let expanded = expand_tilde("~/test_dir/file.nc");
        assert!(!expanded.to_string_lossy().starts_with("~/"));

        let unexpanded = expand_tilde("./data/sample.nc");
        assert_eq!(unexpanded.to_string_lossy(), "./data/sample.nc");
    }

    #[test]
    fn test_infer_format_procedural() {
        assert_eq!(
            infer_format("procedural://volume4d"),
            Ok(Format::Procedural(ProceduralKind::Volume4D))
        );
        assert_eq!(
            infer_format("procedural://matrix"),
            Ok(Format::Procedural(ProceduralKind::Random))
        );
        assert_eq!(
            infer_format("procedural://random"),
            Ok(Format::Procedural(ProceduralKind::Random))
        );
        assert_eq!(
            infer_format("procedural://matrix2d"),
            Ok(Format::Procedural(ProceduralKind::Random))
        );
        assert_eq!(
            infer_format("procedural://irregular"),
            Ok(Format::Procedural(ProceduralKind::Random))
        );
    }

    #[test]
    fn test_infer_format_remote() {
        assert_eq!(
            infer_format("https://s3.bgc-jena.mpg.de/esdl.zarr"),
            Ok(Format::Zarr)
        );
        assert_eq!(infer_format("s3://bucket/dataset.zarr"), Ok(Format::Zarr));
        assert_eq!(
            infer_format("https://example.com/repo_icechunk"),
            Ok(Format::Icechunk)
        );
        assert_eq!(
            infer_format("s3://bucket/icechunk_store"),
            Ok(Format::Icechunk)
        );
        assert_eq!(
            infer_format("icechunk+s3://my-bucket/dataset"),
            Ok(Format::Icechunk)
        );
        assert_eq!(
            infer_format("icechunk+https://example.com/repo"),
            Ok(Format::Icechunk)
        );
        assert_eq!(
            infer_format("vcc://container-bucket/key"),
            Ok(Format::Icechunk)
        );
    }

    #[test]
    fn test_infer_format_supported_and_unsupported() {
        assert_eq!(infer_format("/data/sample.nc"), Ok(Format::NetCdf));
        assert_eq!(infer_format("/data/sample.nc4"), Ok(Format::NetCdf));
        assert_eq!(infer_format("/data/sample.h5"), Ok(Format::NetCdf));
        assert_eq!(infer_format("/data/sample.hdf5"), Ok(Format::NetCdf));
        assert_eq!(infer_format("/data/sample.cdf"), Ok(Format::NetCdf));
        assert_eq!(infer_format("netcdf:///path/to/data"), Ok(Format::NetCdf));
        assert_eq!(infer_format("/path/to/dataset.zarr"), Ok(Format::Zarr));
        assert_eq!(infer_format("/path/to/icechunk_repo"), Ok(Format::Icechunk));
        assert_eq!(infer_format("file:///data/sample.nc"), Ok(Format::NetCdf));
        assert_eq!(infer_format("file:///data/dataset.zarr"), Ok(Format::Zarr));
        assert_eq!(infer_format("/data/elevation.tif"), Ok(Format::GeoTiff));
        assert_eq!(infer_format("/data/satellite.tiff"), Ok(Format::GeoTiff));
        assert_eq!(infer_format("/data/imagery.cog"), Ok(Format::GeoTiff));
        assert_eq!(
            infer_format(
                "https://sentinel-cogs.s3.us-west-2.amazonaws.com/sentinel-s2-l2a-cogs/36/Q/WD/2020/7/S2A_36QWD_20200701_0_L2A/TCI.tif"
            ),
            Ok(Format::GeoTiff)
        );
        assert_eq!(
            infer_format("https://example.com/data/elevation.tif?download=1"),
            Ok(Format::GeoTiff)
        );
        assert_eq!(
            infer_format("s3://bucket/sentinel/raster.cog"),
            Ok(Format::GeoTiff)
        );
        assert_eq!(
            infer_format("https://example.com/model/output.nc"),
            Ok(Format::NetCdf)
        );
        for grib in [
            "/data/hrrr.t06z.wrfsfcf01.grib2",
            "/data/era5.grib",
            "https://noaa-gfs-bdp-pds.s3.amazonaws.com/gfs.20261113/00/atmos/gfs.t00z.pgrb2.0p25.f000",
            "s3://noaa-hrrr-bdp-pds/hrrr.20261113/conus/hrrr.t00z.wrfsfcf00.grib2",
        ] {
            assert_eq!(infer_format(grib), Ok(Format::Grib), "{grib}");
        }
        for las in [
            "/data/tile.las",
            "/data/TILE.LAZ",
            "/data/tile.copc.laz",
            "https://example.com/lidar/tile.copc.laz?sig=1",
            "s3://bucket/lidar/tile.laz",
        ] {
            assert_eq!(infer_format(las), Ok(Format::Las), "{las}");
        }

        // Unsupported types
        assert_eq!(infer_format("sample.csv"), Err("Type not supported"));
        assert_eq!(infer_format("image.png"), Err("Type not supported"));
        assert_eq!(infer_format("document.pdf"), Err("Type not supported"));
        assert_eq!(infer_format(""), Err("Type not supported"));
    }
}
