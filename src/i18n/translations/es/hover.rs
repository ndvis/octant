use crate::i18n::keys::HoverKey;

pub fn text(key: HoverKey) -> Option<&'static str> {
    Some(match key {
        HoverKey::NoData => "Sin datos",
        HoverKey::MoreFields => "+{} más",
        HoverKey::ChannelN => "Canal {}",
        HoverKey::SeriesLabel => "serie",
        HoverKey::FallbackVariable => "variable",
        HoverKey::FallbackOverlay => "superposición",
        HoverKey::DataValue => "Valor",
        HoverKey::LongitudeDegrees => "Longitud (grados)",
        HoverKey::LatitudeDegrees => "Latitud (grados)",
        HoverKey::AlongAxisNamed => "A lo largo de {} ({})",
        HoverKey::AlongAxis => "A lo largo de {}",
        HoverKey::AxisXLongitude => "X / Longitud",
        HoverKey::AxisYLatitude => "Y / Latitud",
        HoverKey::AxisZDepth => "Z / Profundidad",
        HoverKey::DropDataset => {
            "Suelte un conjunto de datos para visualizarlo (.nc, .h5, .zarr, .icechunk, .tif)"
        }
        HoverKey::LabelN => "etiqueta {}",
        HoverKey::Level => "nivel",
        HoverKey::LevelOfTotal => "{} de {}",
        HoverKey::PointClass => "Clase",
        HoverKey::PointUserClass => "Definida por el usuario",
        HoverKey::PointReturn => "Retorno",
        HoverKey::PointTime => "Tiempo",
        HoverKey::PointWeekSeconds => "{} s en la semana GPS",
        HoverKey::PointIndex => "Punto",
        HoverKey::PointFlags => "Indicadores",
        HoverKey::DegreesValue => "{}°",
        HoverKey::CompassN => "N",
        HoverKey::CompassE => "E",
        HoverKey::CompassS => "S",
        HoverKey::CompassW => "O",
        HoverKey::CompassNorth => "Norte arriba",
        HoverKey::CompassAlignNorth => "Rumbo {}° - arrastra para girar, clic para alinear al Norte",
    })
}
