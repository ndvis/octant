//! Single magic-byte sniffer for single-file array formats (classic NetCDF, GRIB2,
//! MATLAB v7.3, and NetCDF-4 / HDF5), shared by desktop and browser worker opens.

/// Number of leading bytes read to identify a file's format.
pub const SNIFF_BYTES: usize = crate::data::backends::grib::SIGNATURE_BYTES;

/// The single-file array format detected from a file's leading bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    /// Classic NetCDF (CDF-1, CDF-2 64-bit offset, CDF-5 64-bit data).
    Classic,
    /// GRIB2 (with or without a leading WMO bulletin header).
    Grib,
    /// MATLAB `.mat` file (v7.3 HDF5, or pre-v7.3 which `PureReader` refuses with its reason).
    Matlab,
    /// NetCDF-4 / HDF5 (fallback when no other signature matches).
    Hdf5,
}

impl FileFormat {
    /// Whether desktop opens must bypass netCDF-C and use the pure-Rust readers.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn is_pure_only(self) -> bool {
        matches!(self, Self::Grib | Self::Matlab)
    }
}

/// Identifies the format of a file from its first [`SNIFF_BYTES`] bytes.
pub fn sniff(head: &[u8]) -> FileFormat {
    if crate::data::backends::grib::is_grib(head) {
        FileFormat::Grib
    } else if crate::data::backends::netcdf::classic::is_classic(head) {
        FileFormat::Classic
    } else if head.starts_with(b"MATLAB") {
        FileFormat::Matlab
    } else {
        FileFormat::Hdf5
    }
}

#[cfg(test)]
mod tests {
    use super::{FileFormat, sniff};

    #[test]
    fn detects_classic_netcdf_variants() {
        assert_eq!(sniff(b"CDF\x01rest"), FileFormat::Classic);
        assert_eq!(sniff(b"CDF\x02rest"), FileFormat::Classic);
        assert_eq!(sniff(b"CDF\x05rest"), FileFormat::Classic);
        // Non-classic CDF version falls back to HDF5.
        assert_eq!(sniff(b"CDF\x03rest"), FileFormat::Hdf5);
    }

    #[test]
    fn detects_grib_with_and_without_wmo_bulletin_header() {
        assert_eq!(sniff(b"GRIB\x00\x00\x00\x02"), FileFormat::Grib);
        assert_eq!(
            sniff(b"00001234\r\r\nSMXX01 KWBC 010000\r\r\nGRIB\x00\x00\x00\x02"),
            FileFormat::Grib
        );
    }

    #[test]
    fn other_signatures_win_over_embedded_grib_text() {
        assert_eq!(sniff(b"CDF\x01GRIB"), FileFormat::Classic);
        assert_eq!(sniff(b"\x89HDF\r\n\x1a\nGRIB"), FileFormat::Hdf5);
        assert_eq!(
            sniff(b"MATLAB 7.3 MAT-file, Platform: GLNXA64, GRIB"),
            FileFormat::Matlab
        );
        assert_eq!(sniff(b"MATLAB 5.0 MAT-file"), FileFormat::Matlab);
    }

    #[test]
    fn defaults_to_hdf5() {
        assert_eq!(sniff(b"\x89HDF\r\n\x1a\n"), FileFormat::Hdf5);
        assert_eq!(sniff(b""), FileFormat::Hdf5);
    }
}
