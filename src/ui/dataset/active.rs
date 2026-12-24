use crate::app::OctantApp;
use crate::app::{Format, ProceduralKind};
use crate::i18n::{DatasetKey, fill, tr};
use crate::ui::icons::{Icon, IconSize, IconTone, UiIconExt};

/// Renders the currently loaded dataset summary card and quick actions.
pub fn show_active_dataset(app: &mut OctantApp, ui: &mut egui::Ui) {
    let Some(meta) = &app.selected.metadata else {
        show_active_empty(ui);
        return;
    };
    let format = app.selected.format;
    let target = app.selected.store_target.as_str();
    let name = meta.name.as_str();
    let var_count = meta.variables.iter().filter(|v| !v.is_rgb()).count();
    let store_type = meta.store_type.as_str();

    let action = show_active_card(ui, format, target, name, var_count, store_type);
    if action.inspect_variables {
        app.set_panel_open(crate::ui::panel_layout::Panel::Variables, true);
    }
    if action.reload {
        app.submit_typed_source();
    }
}

#[derive(Default)]
struct ActiveAction {
    inspect_variables: bool,
    reload: bool,
}

fn show_active_empty(ui: &mut egui::Ui) {
    egui::Frame::default()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.icon_toned(Icon::Info, IconSize::Sm, IconTone::Muted);
                ui.label(egui::RichText::new(tr(DatasetKey::NoDatasetLoaded)).weak());
            });
        });
}

fn store_badge(kind: Format, uri: &str) -> (Icon, &'static str, IconTone) {
    let remote = crate::data::is_remote_uri(uri);
    match kind {
        Format::Zarr => (
            if remote { Icon::Globe } else { Icon::Folder },
            "Zarr",
            IconTone::Accent,
        ),
        Format::Icechunk => (Icon::Icechunk, "Icechunk", IconTone::Info),
        Format::GeoTiff => (
            if remote { Icon::Globe } else { Icon::Folder },
            "GeoTIFF",
            IconTone::Success,
        ),
        Format::NetCdf => (Icon::Folder, "NetCDF", IconTone::Muted),
        Format::Grib => (Icon::Folder, "GRIB2", IconTone::Muted),
        Format::Las => (Icon::PlotPointCloud, "LiDAR", IconTone::Accent),
        Format::Procedural(ProceduralKind::Volume4D) => (
            Icon::PlotVolume,
            tr(DatasetKey::BadgeVolume4D),
            IconTone::Warning,
        ),
        Format::Procedural(ProceduralKind::Random) => (
            Icon::PlotPlane,
            tr(DatasetKey::BadgeMatrix2D),
            IconTone::Warning,
        ),
    }
}

fn show_active_card(
    ui: &mut egui::Ui,
    kind: Format,
    uri: &str,
    name: &str,
    var_count: usize,
    store_type: &str,
) -> ActiveAction {
    let (badge_icon, badge_text, badge_tone) = store_badge(kind, uri);
    let mut action = ActiveAction::default();

    egui::Frame::default()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.icon_toned(badge_icon, IconSize::Xs, badge_tone);
                ui.label(
                    egui::RichText::new(badge_text)
                        .strong()
                        .color(badge_tone.color(ui.visuals())),
                );
            });

            show_card_metadata(ui, name, uri, var_count, store_type);
            show_card_buttons(ui, &mut action);
        });

    action
}

fn show_card_metadata(
    ui: &mut egui::Ui,
    name: &str,
    uri: &str,
    var_count: usize,
    store_type: &str,
) {
    ui.add(
        egui::Label::new(egui::RichText::new(name).strong()).wrap_mode(egui::TextWrapMode::Wrap),
    );

    if !uri.is_empty() {
        ui.add(
            egui::Label::new(
                egui::RichText::new(uri)
                    .monospace()
                    .color(ui.visuals().weak_text_color()),
            )
            .wrap_mode(egui::TextWrapMode::Wrap),
        )
        .on_hover_ui(|ui| {
            let mut buf = [0u8; 1024];
            ui.label(fill(&mut buf, tr(DatasetKey::TargetUriHover), &[&uri]));
        });
    }

    ui.horizontal_wrapped(|ui| {
        let template = if var_count == 1 {
            tr(DatasetKey::VariableCountOne)
        } else {
            tr(DatasetKey::VariableCountMany)
        };
        let mut buf = [0u8; 96];
        ui.label(egui::RichText::new(fill(&mut buf, template, &[&var_count])).weak());
        if !store_type.is_empty() {
            let mut buf = [0u8; 128];
            let text = crate::utils::stack_str(&mut buf, format_args!("• {store_type}"));
            ui.label(egui::RichText::new(text).weak());
        }
    });
}

fn show_card_buttons(ui: &mut egui::Ui, action: &mut ActiveAction) {
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if ui
            .icon_button(Icon::Variables, tr(DatasetKey::InspectVariables))
            .clicked()
        {
            action.inspect_variables = true;
        }
        if ui
            .icon_button(Icon::Reset, tr(DatasetKey::Reload))
            .clicked()
        {
            action.reload = true;
        }
    });
}
