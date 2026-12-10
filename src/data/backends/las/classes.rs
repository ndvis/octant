//! ASPRS classification codes and their standard names (LAS 1.2-1.4), as data: the hover
//! shows them as the file's vocabulary, as it does CF `flag_meanings`.

/// ASPRS classification table for point formats 0-5 (LAS 1.2/1.3, 5-bit codes 0-31).
pub const ASPRS_CLASSES_LEGACY: &[(u8, &str)] = &[
    (0, "Created, never classified"),
    (1, "Unclassified"),
    (2, "Ground"),
    (3, "Low Vegetation"),
    (4, "Medium Vegetation"),
    (5, "High Vegetation"),
    (6, "Building"),
    (7, "Low Point (Noise)"),
    (8, "Model Key-point"),
    (9, "Water"),
    (12, "Overlap"),
];

/// ASPRS classification table for point formats 6-10 (LAS 1.4 R15, 8-bit codes 0-255).
pub const ASPRS_CLASSES_EXTENDED: &[(u8, &str)] = &[
    (0, "Created, never classified"),
    (1, "Unclassified"),
    (2, "Ground"),
    (3, "Low Vegetation"),
    (4, "Medium Vegetation"),
    (5, "High Vegetation"),
    (6, "Building"),
    (7, "Low Point (Noise)"),
    (8, "Reserved"),
    (9, "Water"),
    (10, "Rail"),
    (11, "Road Surface"),
    (12, "Reserved"),
    (13, "Wire - Guard"),
    (14, "Wire - Conductor"),
    (15, "Transmission Tower"),
    (16, "Wire-structure Connector"),
    (17, "Bridge Deck"),
    (18, "High Noise"),
    (19, "Overhead Structure"),
    (20, "Ignored Ground"),
    (21, "Snow"),
    (22, "Temporal Exclusion"),
];

/// Human-readable ASPRS class name for `code` in point `format`.
pub fn asprs_class_name(format: u8, code: u8) -> Option<&'static str> {
    let table = table_for(format);
    table.iter().find(|&&(c, _)| c == code).map(|&(_, n)| n)
}

/// Builds the CF `flag_values` and `flag_meanings` attribute pair for `Classification`.
pub fn classification_flag_attrs(format: u8) -> (String, String) {
    let table = table_for(format);
    let values: Vec<String> = table.iter().map(|(code, _)| code.to_string()).collect();
    let meanings: Vec<String> = table.iter().map(|(_, n)| n.replace(' ', "_")).collect();
    (values.join(" "), meanings.join(" "))
}

/// The class table of point `format`.
fn table_for(format: u8) -> &'static [(u8, &'static str)] {
    if format < 6 {
        ASPRS_CLASSES_LEGACY
    } else {
        ASPRS_CLASSES_EXTENDED
    }
}
