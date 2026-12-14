//! Where each field sits in a LAS point record (formats 0-10, LAS 1.4 R15 tables 7-17), read
//! straight from the record's bytes: a column decode touches only its field, with no
//! per-point parse or allocation.

use super::bytes::{f64_at, i16_at, i32_at, u16_at};

/// Byte offsets of one point format's optional fields, and where its extra bytes start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// Formats 6-10: three flag bytes, 16-bit scan angle.
    extended: bool,
    gps: Option<usize>,
    rgb: Option<usize>,
    nir: Option<usize>,
    /// Start of the extra bytes: the format's own record length.
    extra: usize,
}

/// The return and classification bits of one record.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Flags {
    pub return_number: u8,
    pub number_of_returns: u8,
    pub scan_direction: bool,
    pub edge_of_flight_line: bool,
    pub classification: u8,
    pub synthetic: bool,
    pub key_point: bool,
    pub withheld: bool,
    pub overlap: bool,
    pub scanner_channel: u8,
}

impl Layout {
    /// The layout of point `format`, whose records are `record_length` bytes.
    pub fn of(format: u8, record_length: u16) -> Result<Self, String> {
        // (extended, gps, rgb, nir, base length)
        let (extended, gps, rgb, nir, base) = match format {
            0 => (false, None, None, None, 20),
            1 => (false, Some(20), None, None, 28),
            2 => (false, None, Some(20), None, 26),
            3 => (false, Some(20), Some(28), None, 34),
            4 => (false, Some(20), None, None, 57),
            5 => (false, Some(20), Some(28), None, 63),
            6 => (true, Some(22), None, None, 30),
            7 => (true, Some(22), Some(30), None, 36),
            8 => (true, Some(22), Some(30), Some(36), 38),
            9 => (true, Some(22), None, None, 59),
            10 => (true, Some(22), Some(30), Some(36), 67),
            _ => return Err(format!("Unsupported LAS point format {format}")),
        };
        if usize::from(record_length) < base {
            return Err(format!(
                "LAS point record length {record_length} is shorter than format {format}'s {base}"
            ));
        }
        Ok(Self {
            extended,
            gps,
            rgb,
            nir,
            extra: base,
        })
    }

    /// The stored integer coordinates (before scale and offset).
    pub fn xyz(&self, rec: &[u8]) -> [i32; 3] {
        [i32_at(rec, 0), i32_at(rec, 4), i32_at(rec, 8)]
    }

    pub fn intensity(&self, rec: &[u8]) -> u16 {
        u16_at(rec, 12)
    }

    pub fn flags(&self, rec: &[u8]) -> Flags {
        let byte = |at: usize| rec.get(at).copied().unwrap_or(0);
        let bit = |b: u8, n: u8| (b >> n) & 1 != 0;
        let (b0, b1) = (byte(14), byte(15));
        if self.extended {
            Flags {
                return_number: b0 & 0x0F,
                number_of_returns: b0 >> 4,
                synthetic: bit(b1, 0),
                key_point: bit(b1, 1),
                withheld: bit(b1, 2),
                overlap: bit(b1, 3),
                scanner_channel: (b1 >> 4) & 0x03,
                scan_direction: bit(b1, 6),
                edge_of_flight_line: bit(b1, 7),
                classification: byte(16),
            }
        } else {
            Flags {
                return_number: b0 & 0x07,
                number_of_returns: (b0 >> 3) & 0x07,
                scan_direction: bit(b0, 6),
                edge_of_flight_line: bit(b0, 7),
                classification: b1 & 0x1F,
                synthetic: bit(b1, 5),
                key_point: bit(b1, 6),
                withheld: bit(b1, 7),
                overlap: false,
                scanner_channel: 0,
            }
        }
    }

    /// Scan angle in degrees (whole-degree rank before format 6, 0.006 degree steps after).
    pub fn scan_angle_deg(&self, rec: &[u8]) -> f32 {
        if self.extended {
            f32::from(i16_at(rec, 18)) * 0.006
        } else {
            f32::from(rec.get(16).map_or(0, |&b| b as i8))
        }
    }

    pub fn user_data(&self, rec: &[u8]) -> u8 {
        rec.get(17).copied().unwrap_or(0)
    }

    pub fn point_source_id(&self, rec: &[u8]) -> u16 {
        u16_at(rec, if self.extended { 20 } else { 18 })
    }

    pub fn gps_time(&self, rec: &[u8]) -> Option<f64> {
        self.gps.map(|at| f64_at(rec, at))
    }

    pub fn rgb(&self, rec: &[u8]) -> Option<[u16; 3]> {
        self.rgb
            .map(|at| [u16_at(rec, at), u16_at(rec, at + 2), u16_at(rec, at + 4)])
    }

    pub fn nir(&self, rec: &[u8]) -> Option<u16> {
        self.nir.map(|at| u16_at(rec, at))
    }

    /// The record's extra bytes (empty when it has none).
    pub fn extra_bytes<'a>(&self, rec: &'a [u8]) -> &'a [u8] {
        rec.get(self.extra..).unwrap_or(&[])
    }
}
