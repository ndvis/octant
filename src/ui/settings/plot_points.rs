//! Settings panel options for `PlotType::Points` (scattered 3D point clouds).

use super::GROUP_GAP;
use crate::app::OctantApp;
use crate::app::PointsPlotConfig;
use crate::i18n::{PlotOptionsKey as K, SettingsKey, VariablesKey, tr};
use crate::ui::flow_row::{SliderLabel, labeled_slider};
use crate::ui::number_input::LocalizedInput;

pub(crate) fn show_points_options(app: &mut OctantApp, ui: &mut egui::Ui) {
    // The plotted file's attributes (`PointsState::attributes`), borrowed beside the settings.
    let attrs = (app.layers.base.data.scattered.as_ref()).map_or(&[][..], |s| &s.attributes[..]);
    let cfg = &mut app.view.plot_configs.points;
    ui.horizontal(|ui| {
        ui.label(tr(SettingsKey::Color));
        egui::ComboBox::from_id_salt("points_color_by")
            .selected_text(cfg.color_by.as_str())
            .show_ui(ui, |ui| {
                for name in attrs {
                    if ui.selectable_label(cfg.color_by == *name, name).clicked() {
                        cfg.color_by.clone_from(name);
                    }
                }
            });
    });
    ui.add_space(GROUP_GAP);
    labeled_slider(
        ui,
        "points_size",
        SliderLabel::After(tr(K::Size)),
        egui::Slider::new(&mut cfg.point_size, PointsPlotConfig::POINT_SIZE).localized(),
    );
    labeled_slider(
        ui,
        "points_z_scale",
        SliderLabel::After(tr(K::ZScale)),
        egui::Slider::new(&mut cfg.vertical_exaggeration, PointsPlotConfig::Z_SCALE)
            .localized()
            .logarithmic(true),
    );
    ui.add_space(GROUP_GAP);
    budget_slider(ui, cfg);
    ui.add_space(GROUP_GAP);
    show_size_by(ui, cfg, attrs);
}

/// The largest point budget offered, in millions (the browser's memory is smaller).
#[cfg(target_arch = "wasm32")]
const MAX_BUDGET_M: f32 = 20.0;
#[cfg(not(target_arch = "wasm32"))]
const MAX_BUDGET_M: f32 = 50.0;

/// The point budget, in millions: each new budget reloads the points, so a drag keeps its
/// value in egui's memory and applies it only when it stops.
fn budget_slider(ui: &mut egui::Ui, cfg: &mut PointsPlotConfig) {
    let id = egui::Id::unique("points_budget_dragged");
    let mut budget_m =
        (ui.data(|d| d.get_temp::<f32>(id))).unwrap_or((cfg.point_budget as f32) / 1_000_000.0);
    let response = labeled_slider(
        ui,
        "points_budget",
        SliderLabel::After(tr(K::PointBudget)),
        egui::Slider::new(&mut budget_m, 0.5..=MAX_BUDGET_M)
            .localized()
            .step_by(0.5),
    );
    if response.dragged() {
        ui.data_mut(|d| d.insert_temp(id, budget_m));
        return;
    }
    ui.data_mut(|d| d.remove::<f32>(id));
    if response.drag_stopped() || response.changed() {
        cfg.point_budget = ((budget_m * 1_000_000.0).round() as usize).max(100_000);
    }
}

/// "Scale by value": the attribute sizing the points, and its size range.
fn show_size_by(ui: &mut egui::Ui, cfg: &mut PointsPlotConfig, attrs: &[String]) {
    let none_label = tr(VariablesKey::RoleNone);
    ui.horizontal(|ui| {
        ui.label(tr(K::ScaleByValue));
        egui::ComboBox::from_id_salt("points_size_by")
            .selected_text(cfg.size_by.as_deref().unwrap_or(none_label))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut cfg.size_by, None, none_label);
                for name in attrs {
                    let selected = cfg.size_by.as_deref() == Some(name.as_str());
                    if ui.selectable_label(selected, name).clicked() {
                        cfg.size_by = Some(name.clone());
                    }
                }
            });
    });
    if cfg.size_by.is_none() {
        return;
    }
    labeled_slider(
        ui,
        "points_size_min",
        SliderLabel::After(tr(K::SizeMinFactor)),
        egui::Slider::new(&mut cfg.size_min_factor, PointsPlotConfig::SIZE_MIN_FACTOR).localized(),
    );
    labeled_slider(
        ui,
        "points_size_max",
        SliderLabel::After(tr(K::SizeMaxFactor)),
        egui::Slider::new(&mut cfg.size_max_factor, PointsPlotConfig::SIZE_MAX_FACTOR).localized(),
    );
}
