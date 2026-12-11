use crate::i18n::keys::HoverKey;

pub fn text(key: HoverKey) -> Option<&'static str> {
    Some(match key {
        HoverKey::NoData => "Nessun dato",
        HoverKey::MoreFields => "+{} altri",
        HoverKey::ChannelN => "Canale {}",
        HoverKey::SeriesLabel => "serie",
        HoverKey::FallbackVariable => "variabile",
        HoverKey::FallbackOverlay => "sovrapposizione",
        HoverKey::DataValue => "Valore del dato",
        HoverKey::LongitudeDegrees => "Longitudine (gradi)",
        HoverKey::LatitudeDegrees => "Latitudine (gradi)",
        HoverKey::AlongAxisNamed => "Lungo {} ({})",
        HoverKey::AlongAxis => "Lungo {}",
        HoverKey::AxisXLongitude => "X / Longitudine",
        HoverKey::AxisYLatitude => "Y / Latitudine",
        HoverKey::AxisZDepth => "Z / Profondità",
        HoverKey::DropDataset => {
            "Rilascia un set di dati da visualizzare (.nc, .h5, .zarr, .icechunk, .tif)"
        }
        HoverKey::LabelN => "etichetta {}",
        HoverKey::Level => "livello",
        HoverKey::LevelOfTotal => "{} di {}",
        HoverKey::PointClass => "Classe",
        HoverKey::PointUserClass => "Definita dall'utente",
        HoverKey::PointReturn => "Ritorno",
        HoverKey::PointTime => "Tempo",
        HoverKey::PointWeekSeconds => "{} s nella settimana GPS",
        HoverKey::PointIndex => "Punto",
        HoverKey::PointFlags => "Flag",
        HoverKey::DegreesValue => "{}°",
        HoverKey::CompassN => "N",
        HoverKey::CompassE => "E",
        HoverKey::CompassS => "S",
        HoverKey::CompassW => "O",
        HoverKey::CompassNorth => "Nord in alto",
        HoverKey::CompassAlignNorth => "Direzione {}° - trascina per ruotare, clicca per allineare a Nord",
    })
}
