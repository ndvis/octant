//! ASPRS LAS 1.4 Extra Bytes VLR (`LASF_Spec` / record ID 4, 192-byte descriptors).

use super::bytes::{f64_at, i64_at, trim_nul, u64_at};

pub const EXTRA_BYTES_RECORD_SIZE: usize = 192;

/// Scalar data type of an Extra Bytes dimension (ASPRS LAS 1.4 R15 Table 24).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraDataType {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    U64,
    I64,
    F32,
    F64,
}

impl ExtraDataType {
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::U8),
            2 => Some(Self::I8),
            3 => Some(Self::U16),
            4 => Some(Self::I16),
            5 => Some(Self::U32),
            6 => Some(Self::I32),
            7 => Some(Self::U64),
            8 => Some(Self::I64),
            9 => Some(Self::F32),
            10 => Some(Self::F64),
            _ => None,
        }
    }

    pub fn byte_size(self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
            Self::U32 | Self::I32 | Self::F32 => 4,
            Self::U64 | Self::I64 | Self::F64 => 8,
        }
    }

    pub fn dtype_name(self) -> &'static str {
        match self {
            Self::U8 => "uint8",
            Self::I8 => "int8",
            Self::U16 => "uint16",
            Self::I16 => "int16",
            Self::U32 => "uint32",
            Self::I32 => "int32",
            Self::U64 => "uint64",
            Self::I64 => "int64",
            Self::F32 => "float32",
            Self::F64 => "float64",
        }
    }

    /// Reads one raw value from `bytes` (at least `self.byte_size()` bytes) as `f64`.
    pub fn read_f64(self, bytes: &[u8]) -> Option<f64> {
        match self {
            Self::U8 => bytes.first().map(|&b| f64::from(b)),
            Self::I8 => bytes.first().map(|&b| f64::from(b as i8)),
            Self::U16 => {
                let b: [u8; 2] = bytes.get(0..2)?.try_into().ok()?;
                Some(f64::from(u16::from_le_bytes(b)))
            }
            Self::I16 => {
                let b: [u8; 2] = bytes.get(0..2)?.try_into().ok()?;
                Some(f64::from(i16::from_le_bytes(b)))
            }
            Self::U32 => {
                let b: [u8; 4] = bytes.get(0..4)?.try_into().ok()?;
                Some(f64::from(u32::from_le_bytes(b)))
            }
            Self::I32 => {
                let b: [u8; 4] = bytes.get(0..4)?.try_into().ok()?;
                Some(f64::from(i32::from_le_bytes(b)))
            }
            Self::U64 => {
                let b: [u8; 8] = bytes.get(0..8)?.try_into().ok()?;
                Some(u64::from_le_bytes(b) as f64)
            }
            Self::I64 => {
                let b: [u8; 8] = bytes.get(0..8)?.try_into().ok()?;
                Some(i64::from_le_bytes(b) as f64)
            }
            Self::F32 => {
                let b: [u8; 4] = bytes.get(0..4)?.try_into().ok()?;
                Some(f64::from(f32::from_le_bytes(b)))
            }
            Self::F64 => {
                let b: [u8; 8] = bytes.get(0..8)?.try_into().ok()?;
                Some(f64::from_le_bytes(b))
            }
        }
    }
}

/// One parsed extra-byte field descriptor.
#[derive(Debug, Clone)]
pub struct ExtraDimSpec {
    pub name: String,
    pub data_type: ExtraDataType,
    /// Byte offset inside the point record's extra-bytes slice.
    pub byte_offset: usize,
    pub scale: Option<f64>,
    pub offset: Option<f64>,
    pub no_data: Option<f64>,
}

impl ExtraDimSpec {
    /// Decodes one value from a point's `extra_bytes` slice into `f32` (`NaN` for `no_data`).
    pub fn decode_f32(&self, extra_bytes: &[u8]) -> f32 {
        // Saturating float narrowing, as the colour columns hold `f32`s.
        self.decode_f64(extra_bytes) as f32
    }

    /// The scaled value at full precision (hover); `NaN` when missing or no-data.
    pub fn decode_f64(&self, extra_bytes: &[u8]) -> f64 {
        let Some(slice) = extra_bytes.get(self.byte_offset..) else {
            return f64::NAN;
        };
        let Some(raw) = self.data_type.read_f64(slice) else {
            return f64::NAN;
        };
        if let Some(nd) = self.no_data
            && (raw == nd || (raw.is_nan() && nd.is_nan()))
        {
            return f64::NAN;
        }
        raw * self.scale.unwrap_or(1.0) + self.offset.unwrap_or(0.0)
    }
}

/// Parses all `LASF_Spec` / record ID 4 VLRs into extra-byte dimension specs.
pub fn parse_extra_bytes_vlr(data: &[u8]) -> Vec<ExtraDimSpec> {
    let mut specs = Vec::new();
    let mut byte_offset = 0usize;

    for rec in data.as_chunks::<EXTRA_BYTES_RECORD_SIZE>().0 {
        let type_code = rec[2];
        let options = rec[3];
        let name = trim_nul(rec.get(4..36).unwrap_or(&[]));

        let has_no_data = (options & 0x01) != 0;
        let has_scale = (options & 0x08) != 0;
        let has_offset = (options & 0x10) != 0;

        // Data type 0 = undocumented extra bytes (options = byte count).
        if type_code == 0 {
            byte_offset = byte_offset.saturating_add(usize::from(options));
            continue;
        }

        let Some((dtype, arity)) = type_and_arity(type_code) else {
            continue;
        };
        let elem_size = dtype.byte_size();
        for comp in 0..arity {
            let comp_name = match (arity, name.is_empty()) {
                (1, true) => format!("Extra_{byte_offset}"),
                (1, false) => name.to_owned(),
                _ => format!("{name}_{comp}"),
            };
            let no_data = has_no_data.then(|| read_no_data(dtype, rec, 40 + comp * 8));
            let scale = has_scale.then(|| f64_at(rec, 112 + comp * 8));
            let offset = has_offset.then(|| f64_at(rec, 136 + comp * 8));
            specs.push(ExtraDimSpec {
                name: comp_name,
                data_type: dtype,
                byte_offset,
                scale,
                offset,
                no_data,
            });
            byte_offset = byte_offset.saturating_add(elem_size);
        }
    }
    specs
}

/// An extra-bytes type code's element type and component count: 1-10 scalars, 11-20
/// pairs, 21-30 triples.
fn type_and_arity(type_code: u8) -> Option<(ExtraDataType, usize)> {
    let (base, arity) = match type_code {
        1..=10 => (type_code, 1),
        11..=20 => (type_code - 10, 2),
        21..=30 => (type_code - 20, 3),
        _ => return None,
    };
    Some((ExtraDataType::from_code(base)?, arity))
}

fn read_no_data(dtype: ExtraDataType, bytes: &[u8], at: usize) -> f64 {
    // ASPRS LAS 1.4 stores no_data in an 8-byte union matching the signedness/floatness.
    match dtype {
        ExtraDataType::U8 | ExtraDataType::U16 | ExtraDataType::U32 | ExtraDataType::U64 => {
            u64_at(bytes, at) as f64
        }
        ExtraDataType::I8 | ExtraDataType::I16 | ExtraDataType::I32 | ExtraDataType::I64 => {
            i64_at(bytes, at) as f64
        }
        ExtraDataType::F32 | ExtraDataType::F64 => f64_at(bytes, at),
    }
}
