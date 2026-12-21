use super::DataSource;
use crate::Format;

#[test]
fn test_data_source_instantiation() {
    let ds = DataSource::new(
        "test_cog",
        Format::GeoTiff,
        "https://example.com/raster.cog",
        "Example COG",
    );
    assert_eq!(ds.id, "test_cog");
    assert_eq!(ds.format, Format::GeoTiff);
    assert_eq!(ds.uri, "https://example.com/raster.cog");
    assert_eq!(ds.display_name, "Example COG");
}
