//! `Range: bytes=...` headers (one range; several are answered whole).

/// What a `Range` header asks of a file of `size` bytes.
#[derive(Debug, PartialEq)]
pub enum Range {
    /// No (usable) range: the whole file.
    Whole,
    /// Bytes `start..=end`.
    Part(u64, u64),
    /// Outside the file: `416`.
    Unsatisfiable,
}

pub fn parse(header: Option<&str>, size: u64) -> Range {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return Range::Whole;
    };
    let Some((first, last)) = spec.split_once('-') else {
        return Range::Whole;
    };
    if spec.contains(',') {
        return Range::Whole;
    }
    let (start, end) = match (first.parse::<u64>(), last.parse::<u64>()) {
        (Ok(start), Ok(end)) => (start, end.min(size.saturating_sub(1))),
        (Ok(start), Err(_)) if last.is_empty() => (start, size.saturating_sub(1)),
        (Err(_), Ok(suffix)) if first.is_empty() => {
            (size.saturating_sub(suffix), size.saturating_sub(1))
        }
        _ => return Range::Whole,
    };
    if start > end || start >= size {
        return Range::Unsatisfiable;
    }
    Range::Part(start, end)
}

#[cfg(test)]
mod tests {
    use super::{Range, parse};

    #[test]
    fn ranges() {
        assert_eq!(parse(Some("bytes=0-15"), 100), Range::Part(0, 15));
        assert_eq!(parse(Some("bytes=90-"), 100), Range::Part(90, 99));
        assert_eq!(parse(Some("bytes=-10"), 100), Range::Part(90, 99));
        assert_eq!(parse(Some("bytes=50-500"), 100), Range::Part(50, 99));
        assert_eq!(parse(Some("bytes=100-"), 100), Range::Unsatisfiable);
        assert_eq!(parse(Some("bytes=5-2"), 100), Range::Unsatisfiable);
        assert_eq!(parse(Some("bytes=0-"), 0), Range::Unsatisfiable);
        assert_eq!(parse(Some("bytes=0-1,4-5"), 100), Range::Whole);
        assert_eq!(parse(Some("bytes=-"), 100), Range::Whole);
        assert_eq!(parse(Some("items=0-1"), 100), Range::Whole);
        assert_eq!(parse(None, 100), Range::Whole);
    }
}
