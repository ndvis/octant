//! LAS/LAZ point fields by their PDAL names, and how a file stores GPS time.

use super::extra_bytes::ExtraDimSpec;

/// Seconds in one GPS week (`7 * 86400`); values above this are adjusted standard GPS time
/// regardless of the header's global encoding bit 0.
pub const GPS_WEEK_SECONDS: f64 = 604_800.0;

/// Offset added to adjusted standard GPS time to recover GPS seconds since 1980-01-06T00:00:00Z.
pub const ADJUSTED_GPS_OFFSET: f64 = 1_000_000_000.0;

/// How `GpsTime` values in a LAS file are encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpsTimeKind {
    /// Seconds into an unknown GPS week (`0..604800`).
    WeekSeconds,
    /// Standard GPS seconds since 1980-01-06T00:00:00Z minus 1e9 (leap seconds ignored).
    AdjustedStandard,
}

impl GpsTimeKind {
    /// Determines GPS time kind from global encoding bit 0 and an optional observed value
    /// (e.g. COPC `gpstime_maximum` or first point's `gps_time`).
    pub fn detect(global_encoding: u16, sample_max: Option<f64>) -> Self {
        if let Some(v) = sample_max
            && v.is_finite()
            && v > GPS_WEEK_SECONDS
        {
            return Self::AdjustedStandard;
        }
        if (global_encoding & 0x0001) != 0 {
            Self::AdjustedStandard
        } else {
            Self::WeekSeconds
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::WeekSeconds => "GPS Week Time",
            Self::AdjustedStandard => "Adjusted Standard GPS Time",
        }
    }
}

/// Which LAS field a variable name corresponds to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LasField {
    X,
    Y,
    Z,
    Intensity,
    ReturnNumber,
    NumberOfReturns,
    ScanDirectionFlag,
    EdgeOfFlightLine,
    Classification,
    Synthetic,
    KeyPoint,
    Withheld,
    Overlap,
    ScannerChannel,
    ScanAngleRank,
    ScanAngle,
    UserData,
    PointSourceId,
    GpsTime,
    Rgb,
    RgbaIntensity,
    Red,
    Green,
    Blue,
    Infrared,
    Extra(usize),
}

impl LasField {
    pub fn resolve(name: &str, format: u8, extra_dims: &[ExtraDimSpec]) -> Option<Self> {
        match name {
            "X" => Some(Self::X),
            "Y" => Some(Self::Y),
            "Z" => Some(Self::Z),
            "Intensity" => Some(Self::Intensity),
            "ReturnNumber" => Some(Self::ReturnNumber),
            "NumberOfReturns" => Some(Self::NumberOfReturns),
            "ScanDirectionFlag" => Some(Self::ScanDirectionFlag),
            "EdgeOfFlightLine" => Some(Self::EdgeOfFlightLine),
            "Classification" => Some(Self::Classification),
            "Synthetic" => Some(Self::Synthetic),
            "KeyPoint" => Some(Self::KeyPoint),
            "Withheld" => Some(Self::Withheld),
            "Overlap" if format >= 6 => Some(Self::Overlap),
            "ScannerChannel" if format >= 6 => Some(Self::ScannerChannel),
            "ScanAngleRank" if format < 6 => Some(Self::ScanAngleRank),
            "ScanAngle" if format >= 6 => Some(Self::ScanAngle),
            "UserData" => Some(Self::UserData),
            "PointSourceId" => Some(Self::PointSourceId),
            "GpsTime" if has_gps_time(format) => Some(Self::GpsTime),
            "RGB" if has_color(format) => Some(Self::Rgb),
            "RGBA (Intensity)" if has_color(format) => Some(Self::RgbaIntensity),
            "Red" if has_color(format) => Some(Self::Red),
            "Green" if has_color(format) => Some(Self::Green),
            "Blue" if has_color(format) => Some(Self::Blue),
            "Infrared" if has_nir(format) => Some(Self::Infrared),
            _ => extra_dims
                .iter()
                .position(|e| e.name == name)
                .map(Self::Extra),
        }
    }
}

pub fn has_gps_time(format: u8) -> bool {
    matches!(format, 1 | 3..=10)
}

pub fn has_color(format: u8) -> bool {
    matches!(format, 2 | 3 | 5 | 7 | 8 | 10)
}

pub fn has_nir(format: u8) -> bool {
    matches!(format, 8 | 10)
}

/// Returns the ordered list of PDAL-named point attributes present in a LAS point `format`
/// plus any extra-byte dimensions.
pub fn available_attributes(format: u8, extra_dims: &[ExtraDimSpec]) -> Vec<String> {
    let mut names = vec![
        "Z".to_owned(),
        "Classification".to_owned(),
        "Intensity".to_owned(),
        "ReturnNumber".to_owned(),
        "NumberOfReturns".to_owned(),
        "ScanDirectionFlag".to_owned(),
        "EdgeOfFlightLine".to_owned(),
        "Synthetic".to_owned(),
        "KeyPoint".to_owned(),
        "Withheld".to_owned(),
    ];
    if format >= 6 {
        names.push("Overlap".to_owned());
        names.push("ScannerChannel".to_owned());
        names.push("ScanAngle".to_owned());
    } else {
        names.push("ScanAngleRank".to_owned());
    }
    names.push("UserData".to_owned());
    names.push("PointSourceId".to_owned());
    if has_gps_time(format) {
        names.push("GpsTime".to_owned());
    }
    if has_color(format) {
        names.push("RGB".to_owned());
        names.push("RGBA (Intensity)".to_owned());
        names.push("Red".to_owned());
        names.push("Green".to_owned());
        names.push("Blue".to_owned());
    }
    if has_nir(format) {
        names.push("Infrared".to_owned());
    }
    for extra in extra_dims {
        names.push(extra.name.clone());
    }
    names
}

/// Builds a `laz::DecompressionSelection` decoding XYZ + the requested fields (formats 6-10).
pub fn selection_for_fields(fields: &[LasField]) -> laz::DecompressionSelection {
    let mut mask = laz::DecompressionSelection::XY_RETURNS_CHANNEL | laz::DecompressionSelection::Z;
    for field in fields {
        mask |= match field {
            LasField::X | LasField::Y | LasField::Z => laz::DecompressionSelection::Z,
            LasField::Intensity => laz::DecompressionSelection::INTENSITY,
            LasField::ReturnNumber | LasField::NumberOfReturns | LasField::ScannerChannel => {
                laz::DecompressionSelection::XY_RETURNS_CHANNEL
            }
            // laz decodes these two bits with the flags layer (`point6.rs`), not the returns.
            LasField::ScanDirectionFlag | LasField::EdgeOfFlightLine => {
                laz::DecompressionSelection::FLAGS
            }
            LasField::Classification => laz::DecompressionSelection::CLASSIFICATION,
            LasField::Synthetic | LasField::KeyPoint | LasField::Withheld | LasField::Overlap => {
                laz::DecompressionSelection::FLAGS
            }
            LasField::ScanAngle | LasField::ScanAngleRank => {
                laz::DecompressionSelection::SCAN_ANGLE
            }
            LasField::UserData => laz::DecompressionSelection::USER_DATA,
            LasField::PointSourceId => laz::DecompressionSelection::POINT_SOURCE_ID,
            LasField::GpsTime => laz::DecompressionSelection::GPS_TIME,
            LasField::Rgb | LasField::Red | LasField::Green | LasField::Blue => {
                laz::DecompressionSelection::RGB
            }
            LasField::RgbaIntensity => {
                laz::DecompressionSelection::RGB | laz::DecompressionSelection::INTENSITY
            }
            LasField::Infrared => laz::DecompressionSelection::NIR,
            LasField::Extra(_) => laz::DecompressionSelection::ALL_EXTRA_BYTES,
        };
    }
    laz::DecompressionSelection(mask)
}
