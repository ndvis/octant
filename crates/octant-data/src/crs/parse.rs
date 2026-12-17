//! Reading a CRS from text: what a person typed (`parse`), and the EPSG codes
//! and WKT that datasets' attributes hold (`discover`).

use super::CrsRef;

/// The CRS a person typed: a proj string, WKT, or an EPSG code (`EPSG:8857`,
/// a bare `8857`); `None` for anything else.
pub fn parse(text: &str) -> Option<CrsRef> {
    let text = text.trim();
    // `+proj=` anywhere, as datasets' `proj4` attributes are read.
    if text.starts_with('+') && text.contains("+proj=") {
        return Some(CrsRef::Proj4(text.into()));
    }
    if is_wkt(text) {
        return Some(wkt_ref(text));
    }
    epsg_code(text).map(CrsRef::Epsg)
}

/// The EPSG code in `text`: `EPSG:n` (any case), a bare `n`, an OGC URL
/// ending in `/EPSG/0/n` or an OGC URN ending in `EPSG::n`.
pub(super) fn epsg_code(text: &str) -> Option<u32> {
    let text = text.trim();
    let prefixed = || {
        let prefix = text.get(..5)?;
        prefix
            .eq_ignore_ascii_case("epsg:")
            .then(|| text.get(5..))
            .flatten()
    };
    let code = (text.rsplit_once("EPSG/0/"))
        .or_else(|| text.rsplit_once("EPSG::"))
        .map(|(_, c)| c)
        .or_else(prefixed)
        .unwrap_or(text);
    code.trim_end_matches('/').parse().ok()
}

/// A WKT's CRS: by the EPSG code it gives its whole CRS, else the WKT itself.
pub(super) fn wkt_ref(wkt: &str) -> CrsRef {
    wkt_epsg(wkt).map_or_else(|| CrsRef::Wkt(wkt.into()), CrsRef::Epsg)
}

/// The EPSG code a WKT gives its whole CRS: its last `AUTHORITY["EPSG","n"]`
/// (WKT1) or `ID["EPSG",n]` (WKT2), when that sits directly in the outermost
/// brackets (the ones inside name its datum, units and so on).
fn wkt_epsg(wkt: &str) -> Option<u32> {
    let at = ["AUTHORITY[\"EPSG\",", "ID[\"EPSG\","]
        .iter()
        .filter_map(|tag| wkt.rfind(tag).map(|i| (i, i + tag.len())))
        .max()?;
    let depth = wkt[..at.0].chars().fold(0i32, |d, c| match c {
        '[' => d + 1,
        ']' => d - 1,
        _ => d,
    });
    let digits = wkt[at.1..].trim_start_matches('"');
    let end = digits.find(|c: char| !c.is_ascii_digit())?;
    (depth == 1).then(|| digits[..end].parse().ok()).flatten()
}

/// Whether `text` reads as WKT (an uppercase keyword, then brackets).
pub fn is_wkt(text: &str) -> bool {
    text.trim_start()
        .starts_with(|c: char| c.is_ascii_uppercase())
        && text.contains('[')
}
