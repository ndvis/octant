//! The Projection section, offered over a heatmap of projected or lon/lat
//! data: what it is drawn in (`app::reprojection::DisplayProjection`).

use crate::app::OctantApp;
use crate::app::reprojection::DisplayProjection;
use crate::i18n::{SettingsKey as K, tr};

pub(crate) fn show_projection_controls(app: &mut OctantApp, ui: &mut egui::Ui) {
    let current = app.display_projection;
    let mut chosen = current;
    egui::ComboBox::from_id_salt("settings_display_projection")
        .selected_text(name(current))
        .show_ui(ui, |ui| {
            for p in DisplayProjection::ALL {
                ui.selectable_value(&mut chosen, p, name(p));
            }
        })
        .response
        .on_hover_ui(|ui| {
            ui.label(tr(K::ProjectionHover));
            ui.label(tr(K::ProjectionPresetNote));
        });
    app.display_projection = chosen;
}

/// The choice's name in the select.
fn name(p: DisplayProjection) -> &'static str {
    match p {
        DisplayProjection::Native => tr(K::ProjectionNative),
        DisplayProjection::LonLat => tr(K::ProjectionLonLat),
        DisplayProjection::EqualEarth => tr(K::ProjectionEqualEarth),
        DisplayProjection::Robinson => tr(K::ProjectionRobinson),
        DisplayProjection::Mollweide => tr(K::ProjectionMollweide),
    }
}
