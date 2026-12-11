use crate::i18n::keys::HoverKey;

pub fn text(key: HoverKey) -> Option<&'static str> {
    Some(match key {
        HoverKey::NoData => "データなし",
        HoverKey::MoreFields => "他 +{} 件",
        HoverKey::ChannelN => "チャンネル {}",
        HoverKey::SeriesLabel => "系列",
        HoverKey::FallbackVariable => "変数",
        HoverKey::FallbackOverlay => "オーバーレイ",
        HoverKey::DataValue => "データ値",
        HoverKey::LongitudeDegrees => "経度 (°)",
        HoverKey::LatitudeDegrees => "緯度 (°)",
        HoverKey::AlongAxisNamed => "{} 方向 ({})",
        HoverKey::AlongAxis => "{} 方向",
        HoverKey::AxisXLongitude => "X / 経度",
        HoverKey::AxisYLatitude => "Y / 緯度",
        HoverKey::AxisZDepth => "Z / 深さ",
        HoverKey::DropDataset => {
            "データセットをドロップして可視化 (.nc, .h5, .zarr, .icechunk, .tif)"
        }
        HoverKey::LabelN => "ラベル {}",
        HoverKey::Level => "レベル",
        HoverKey::LevelOfTotal => "{}/{}",
        HoverKey::PointClass => "クラス",
        HoverKey::PointUserClass => "ユーザー定義",
        HoverKey::PointReturn => "リターン",
        HoverKey::PointTime => "時刻",
        HoverKey::PointWeekSeconds => "GPS週の{}秒",
        HoverKey::PointIndex => "点",
        HoverKey::PointFlags => "フラグ",
        HoverKey::DegreesValue => "{}°",
        HoverKey::CompassN => "北",
        HoverKey::CompassE => "東",
        HoverKey::CompassS => "南",
        HoverKey::CompassW => "西",
        HoverKey::CompassNorth => "北を上",
        HoverKey::CompassAlignNorth => "方位 {}° - ドラッグで回転、クリックで北を上に揃える",
    })
}
