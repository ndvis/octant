//! The Projection section, offered over a heatmap of projected data: whether it
//! is drawn in lon/lat (`app::reprojection`), under the coastlines.

use crate::app::OctantApp;
use crate::i18n::{SettingsKey as K, tr};

pub(crate) fn show_projection_controls(app: &mut OctantApp, ui: &mut egui::Ui) {
    ui.checkbox(&mut app.reproject, tr(K::Reproject))
        .on_hover_text(tr(K::ReprojectHover));
}
