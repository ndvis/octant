//! Little-endian reads and NUL-padded text of LAS headers, VLRs, COPC pages and point records,
//! all bounds-checked: a field past the end of `b` reads as zero.

/// The `N` bytes of `b` at `at`, or zeros past its end.
fn array<const N: usize>(b: &[u8], at: usize) -> [u8; N] {
    at.checked_add(N)
        .and_then(|end| b.get(at..end))
        .and_then(|s| s.try_into().ok())
        .unwrap_or([0; N])
}

pub fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(array(b, at))
}

pub fn i16_at(b: &[u8], at: usize) -> i16 {
    i16::from_le_bytes(array(b, at))
}

pub fn i32_at(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(array(b, at))
}

pub fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(array(b, at))
}

pub fn i64_at(b: &[u8], at: usize) -> i64 {
    i64::from_le_bytes(array(b, at))
}

pub fn f64_at(b: &[u8], at: usize) -> f64 {
    f64::from_le_bytes(array(b, at))
}

/// A NUL-padded text field, trimmed (empty when not UTF-8).
pub fn trim_nul(bytes: &[u8]) -> &str {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    bytes
        .get(..end)
        .and_then(|s| std::str::from_utf8(s).ok())
        .unwrap_or("")
        .trim()
}
