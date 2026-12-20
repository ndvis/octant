//! The Projection section, offered over a heatmap of projected or lon/lat
//! data: what it is drawn in (`app::reprojection::DisplayProjection`), a
//! preset, a recent typed-in CRS, or one typed into the field under the select.

use crate::app::OctantApp;
use crate::app::reprojection::DisplayProjection;
use crate::i18n::{SettingsKey as K, tr};

/// Characters of a typed-in CRS the select shows (a WKT runs long).
const SHOWN_CHARS: usize = 32;

pub(crate) fn show_projection_controls(app: &mut OctantApp, ui: &mut egui::Ui) {
    let current = &app.geo.display_projection;
    let input = &mut app.geo.projection_input;
    let custom = matches!(current, DisplayProjection::Custom(_));
    let mut chosen = None;
    egui::ComboBox::from_id_salt("settings_display_projection")
        .selected_text(name(current))
        .show_ui(ui, |ui| {
            for p in &DisplayProjection::ALL {
                if ui.selectable_label(current == p, name(p)).clicked() {
                    chosen = Some(p.clone());
                }
            }
            for c in &input.recent {
                let shown = matches!(current, DisplayProjection::Custom(d) if d == c);
                let label = ui.selectable_label(shown, cut(&c.input));
                if label.on_hover_text(&*c.input).clicked() {
                    chosen = Some(DisplayProjection::Custom(c.clone()));
                }
            }
            let open = input.open && !custom;
            if ui.selectable_label(open, tr(K::ProjectionCustom)).clicked() {
                input.open = true;
                input.error = None;
            }
        })
        .response
        .on_hover_text(tr(K::ProjectionHover));
    let submitted = (input.open || custom) && custom_field(ui, input);
    if let Some(p) = chosen {
        app.pick_projection(p);
    }
    if submitted {
        let text = app.geo.projection_input.text.clone();
        if let Err(refusal) = app.choose_projection(&text) {
            app.geo.projection_input.error = Some(refusal);
        }
    }
}

/// The typed-in CRS field and what came of the last entry; whether Enter was pressed.
fn custom_field(ui: &mut egui::Ui, input: &mut crate::app::reprojection::ProjectionInput) -> bool {
    let field = egui::TextEdit::singleline(&mut input.text)
        .id_salt("settings_projection_custom")
        .hint_text(tr(K::ProjectionCustomHint))
        .desired_width(f32::INFINITY);
    let response = ui.add(field);
    if let Some(refusal) = &input.error {
        ui.colored_label(ui.visuals().error_fg_color, refusal.headline());
        if let Some(detail) = refusal.detail() {
            ui.weak(detail);
        }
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
        DisplayProjection::Custom(c) => cut(&c.input),
    }
}

/// A typed-in CRS cut short for the select (a WKT runs long).
fn cut(input: &str) -> &str {
    match input.char_indices().nth(SHOWN_CHARS) {
        Some((end, _)) => &input[..end],
        None => input,
    }
}
