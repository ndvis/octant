//! The Projection section, offered over a heatmap of projected or lon/lat
//! data: what it is drawn in (`app::reprojection::DisplayProjection`), a
//! preset, a recent typed-in CRS, or one typed into the field under the select.

use crate::app::OctantApp;
use crate::app::reprojection::DisplayProjection;
use crate::i18n::{SettingsKey as K, tr};

/// Characters of a typed-in CRS the select shows (a WKT runs long).
const SHOWN_CHARS: usize = 32;

pub(crate) fn show_projection_controls(app: &mut OctantApp, ui: &mut egui::Ui) {
    let current = &app.display_projection;
    let input = &mut app.projection_input;
    let custom = matches!(current, DisplayProjection::Custom(_));
    let mut chosen = None;
    egui::ComboBox::from_id_salt("settings_display_projection")
        .selected_text(name(current))
        .show_ui(ui, |ui| {
            let typed = input.recent.iter().cloned().map(DisplayProjection::Custom);
            for p in DisplayProjection::ALL.into_iter().chain(typed) {
                if ui.selectable_label(*current == p, name(&p)).clicked() {
                    chosen = Some(p);
                }
            }
            let open = input.open && !custom;
            if ui.selectable_label(open, tr(K::ProjectionCustom)).clicked() {
                input.open = true;
            }
        })
        .response
        .on_hover_text(tr(K::ProjectionHover));
    let submitted = (input.open || custom) && custom_field(ui, input);
    if let Some(p) = chosen {
        input.open = matches!(p, DisplayProjection::Custom(_));
        input.pending = None;
        input.error = None;
        match p {
            DisplayProjection::Orthographic => app.choose_orthographic(None),
            p => app.display_projection = p,
        }
    }
    if submitted {
        let text = app.projection_input.text.clone();
        // A refusal shows under the field.
        app.choose_custom_projection(&text).ok();
    }
}

/// The typed-in CRS field and what came of the last entry; whether Enter was pressed.
fn custom_field(ui: &mut egui::Ui, input: &mut crate::app::reprojection::ProjectionInput) -> bool {
    let field = egui::TextEdit::singleline(&mut input.text)
        .id_salt("settings_projection_custom")
        .hint_text(tr(K::ProjectionCustomHint))
        .desired_width(f32::INFINITY);
    let response = ui.add(field);
    if let Some(reason) = &input.error {
        ui.colored_label(ui.visuals().error_fg_color, &**reason);
    } else if input.pending.is_some() {
        ui.weak(tr(K::ProjectionCustomPending));
    }
    response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

/// The choice's name in the select: what was typed for a custom one, cut short.
fn name(p: &DisplayProjection) -> &str {
    match p {
        DisplayProjection::Native => tr(K::ProjectionNative),
        DisplayProjection::LonLat => tr(K::ProjectionLonLat),
        DisplayProjection::EqualEarth => tr(K::ProjectionEqualEarth),
        DisplayProjection::Robinson => tr(K::ProjectionRobinson),
        DisplayProjection::Mollweide => tr(K::ProjectionMollweide),
        DisplayProjection::Orthographic => tr(K::ProjectionOrthographic),
        DisplayProjection::Custom(c) => match c.input.char_indices().nth(SHOWN_CHARS) {
            Some((end, _)) => &c.input[..end],
            None => &c.input,
        },
    }
}
