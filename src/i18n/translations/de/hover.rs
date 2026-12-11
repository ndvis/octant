use crate::i18n::keys::HoverKey;

pub fn text(key: HoverKey) -> Option<&'static str> {
    Some(match key {
        HoverKey::NoData => "Keine Daten",
        HoverKey::MoreFields => "+{} weitere",
        HoverKey::ChannelN => "Kanal {}",
        HoverKey::SeriesLabel => "Serie",
        HoverKey::FallbackVariable => "Variable",
        HoverKey::FallbackOverlay => "Überlagerung",
        HoverKey::DataValue => "Datenwert",
        HoverKey::LongitudeDegrees => "Längengrad (°)",
        HoverKey::LatitudeDegrees => "Breitengrad (°)",
        HoverKey::AlongAxisNamed => "Entlang {} ({})",
        HoverKey::AlongAxis => "Entlang {}",
        HoverKey::AxisXLongitude => "X / Längengrad",
        HoverKey::AxisYLatitude => "Y / Breitengrad",
        HoverKey::AxisZDepth => "Z / Tiefe",
        HoverKey::DropDataset => {
            "Datensatz zum Visualisieren ablegen (.nc, .h5, .zarr, .icechunk, .tif)"
        }
        HoverKey::LabelN => "Label {}",
        HoverKey::Level => "Stufe",
        HoverKey::LevelOfTotal => "{} von {}",
        HoverKey::PointClass => "Klasse",
        HoverKey::PointUserClass => "Benutzerdefiniert",
        HoverKey::PointReturn => "Echo",
        HoverKey::PointTime => "Zeit",
        HoverKey::PointWeekSeconds => "{} s in der GPS-Woche",
        HoverKey::PointIndex => "Punkt",
        HoverKey::PointFlags => "Flags",
        HoverKey::DegreesValue => "{}°",
        HoverKey::CompassN => "N",
        HoverKey::CompassE => "O",
        HoverKey::CompassS => "S",
        HoverKey::CompassW => "W",
        HoverKey::CompassNorth => "Norden oben",
        HoverKey::CompassAlignNorth => "Richtung {}° - ziehen zum Drehen, klicken für Nordausrichtung",
    })
}
