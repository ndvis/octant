//! Everything a point source knows about one hovered point, as values and attribute names:
//! the hover card words and formats them in the UI's language (`ui/hover/points_fields.rs`).

use serde::{Deserialize, Serialize};

/// A hovered point's acquisition time.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PointTime {
    /// GPS seconds since 1980-01-06T00:00:00Z.
    Gps(f64),
    /// Seconds into a GPS week the file does not name.
    WeekSeconds(f64),
}

/// One attribute's value of a hovered point.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum DetailValue {
    Int(i64),
    Float(f64),
    Degrees(f32),
    Rgb([u16; 3]),
    /// The attribute's no-data value.
    NoData,
}

/// Decoded attributes of a single hovered point.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PointHoverDetails {
    pub world_xyz: [f64; 3],
    /// The point's index in the file, when batches keep the file's order (not COPC).
    pub point_index: Option<u64>,
    pub total_points: u64,
    /// The class code and its standard name (`None`: a code the standard leaves to users).
    pub classification: Option<(u8, Option<String>)>,
    /// `(return_number, number_of_returns)`.
    pub returns: Option<(u8, u8)>,
    pub time: Option<PointTime>,
    /// `(attribute name, value)` rows, in the order to show them.
    pub rows: Vec<(String, DetailValue)>,
    /// Names of the flag attributes set on the point.
    pub flags: Vec<String>,
}

/// GPS seconds as a UTC date and time (`YYYY-MM-DD hh:mm:ss`, leap seconds ignored).
pub struct GpsUtc(pub f64);

impl std::fmt::Display for GpsUtc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Unix epoch (1970-01-01) to GPS epoch (1980-01-06).
        const GPS_TO_UNIX: i64 = 315_964_800;
        // Saturating float-to-int cast: NaN lands on the epoch.
        let unix_secs = GPS_TO_UNIX.saturating_add(self.0.floor() as i64);
        let days = unix_secs.div_euclid(86_400);
        let rem = unix_secs.rem_euclid(86_400);
        let (year, month, day) = civil_from_days(days);
        let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
        write!(f, "{year:04}-{month:02}-{day:02} {h:02}:{m:02}:{s:02}")
    }
}

/// Howard Hinnant's civil-from-days algorithm (days since 1970-01-01).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}
