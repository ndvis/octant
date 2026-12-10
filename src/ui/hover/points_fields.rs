//! The hover card rows of a point: its class, return, position, time, every other attribute
//! and its flags, worded in the UI's language.

use crate::data::points_details::{DetailValue, GpsUtc, PointHoverDetails, PointTime};
use crate::i18n::{HoverKey, filled, tr};
use crate::ui::hover::field::HoverField;

/// The rows of a point at `world_xyz`, with `size` (its size attribute and value) and what the
/// source read of it (`details`, once it answers).
pub fn point_fields(
    world_xyz: [f64; 3],
    size: Option<(&str, f32)>,
    details: Option<&PointHoverDetails>,
) -> Vec<HoverField> {
    let mut fields = Vec::with_capacity(16);
    if let Some(d) = details {
        if let Some((code, name)) = &d.classification {
            let name = name.as_deref().unwrap_or(tr(HoverKey::PointUserClass));
            fields.push(HoverField::new(
                tr(HoverKey::PointClass),
                format!("{name} ({code})"),
            ));
        }
        if let Some((ret, of)) = d.returns {
            let value = filled(tr(HoverKey::LevelOfTotal), &[&ret, &of]);
            fields.push(HoverField::new(tr(HoverKey::PointReturn), value));
        }
    }
    if let Some((name, value)) = size {
        fields.push(HoverField::new(name, format!("{value:.3}")));
    }
    for (axis, v) in ["X", "Y", "Z"].into_iter().zip(world_xyz) {
        fields.push(HoverField::new(axis, format!("{v:.3}")));
    }
    let Some(d) = details else {
        return fields;
    };
    if let Some(time) = d.time {
        fields.push(HoverField::new(tr(HoverKey::PointTime), time_text(time)));
    }
    for (name, value) in &d.rows {
        fields.push(HoverField::new(name.as_str(), value_text(*value)));
    }
    if !d.flags.is_empty() {
        fields.push(HoverField::new(
            tr(HoverKey::PointFlags),
            d.flags.join(", "),
        ));
    }
    // COPC batches do not keep the file's order, so there is no index to show.
    if let Some(point_index) = d.point_index {
        let index = filled(tr(HoverKey::LevelOfTotal), &[&point_index, &d.total_points]);
        fields.push(HoverField::new(tr(HoverKey::PointIndex), index));
    }
    fields
}

fn time_text(time: PointTime) -> String {
    match time {
        PointTime::Gps(t) => GpsUtc(t).to_string(),
        PointTime::WeekSeconds(s) => {
            filled(tr(HoverKey::PointWeekSeconds), &[&format_args!("{s:.3}")])
        }
    }
}

fn value_text(value: DetailValue) -> String {
    match value {
        DetailValue::Int(v) => v.to_string(),
        DetailValue::Float(v) => format!("{v:.3}"),
        DetailValue::Degrees(v) => filled(tr(HoverKey::DegreesValue), &[&format_args!("{v:.1}")]),
        DetailValue::Rgb([r, g, b]) => format!("{r}, {g}, {b}"),
        DetailValue::NoData => tr(HoverKey::NoData).to_owned(),
    }
}
