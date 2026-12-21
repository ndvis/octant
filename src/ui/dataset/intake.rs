use crate::app::OctantApp;
use crate::app::{Format, ProceduralKind};
use crate::i18n::{CommonKey, DatasetKey, tr};
use crate::ui::flow_row;
use crate::ui::icons::{Icon, UiIconExt, icon_button_width};

const SAMPLE_PRESETS: [(DatasetKey, &str, Option<Format>); 4] = [
    (
        DatasetKey::SampleSeasFire,
        "https://s3.bgc-jena.mpg.de:9000/misc/seasfire_rechunked.zarr",
        Some(Format::Zarr),
    ),
    (
        DatasetKey::SampleSentinel2,
        "https://sentinel-cogs.s3.us-west-2.amazonaws.com/sentinel-s2-l2a-cogs/36/Q/WD/2020/7/S2A_36QWD_20200701_0_L2A/TCI.tif",
        Some(Format::GeoTiff),
    ),
    (
        DatasetKey::FormatVolume4D,
        "procedural://volume4d",
        Some(Format::Procedural(ProceduralKind::Volume4D)),
    ),
    (
        DatasetKey::SampleMatrixTest,
        "procedural://matrix2d",
        Some(Format::Procedural(ProceduralKind::Random)),
    ),
];

/// Renders the source intake controls: URL/path text input, its format
/// (`format_pick.rs`), quick sample presets, gallery opener, and drop zone.
pub fn show_source_intake(app: &mut OctantApp, ui: &mut egui::Ui) {
    ui.label(egui::RichText::new(tr(DatasetKey::SourceUrlOrPath)).strong());

    let has_input = !app.selected.store_target.is_empty();
    if show_input_bar(app, ui) {
        app.submit_typed_source();
    }

    ui.add_space(4.0);
    super::format_pick::show_format_pick(app, ui);

    ui.add_space(4.0);
    show_intake_actions(app, ui, has_input);

    ui.add_space(6.0);
    crate::ui::drop_zone::show_drop_zone(ui, None, 54.0);
}

/// Narrowest the source field gets beside the Load button; any narrower and
/// the button moves below it.
const MIN_FIELD_W: f32 = 100.0;

/// The source field and the Load button; whether either submitted it.
fn show_input_bar(app: &mut OctantApp, ui: &mut egui::Ui) -> bool {
    let (load, loading) = (tr(DatasetKey::Load), tr(CommonKey::Loading));
    let [load_w, loading_w] = flow_row::cached_widths(ui, "dataset_load", (load, loading), |ui| {
        [icon_button_width(ui, load), icon_button_width(ui, loading)]
    });
    // Room for the button at its widest label, so the field keeps its width
    // while loading.
    let button_w = load_w.max(loading_w);
    let target = &mut app.selected.store_target;
    if flow_row::fits(ui, &[MIN_FIELD_W, button_w]) {
        ui.horizontal(|ui| {
            let spacing = ui.spacing().item_spacing.x;
            let field_w = ui.available_width() - button_w - spacing;
            let entered = source_field(ui, target, field_w);
            load_button(ui, app.data.is_loading) || entered
        })
        .inner
    } else {
        let entered = source_field(ui, target, ui.available_width());
        let mut clicked = false;
        flow_row::right_aligned(ui, &[button_w], |ui, _| {
            clicked = load_button(ui, app.data.is_loading);
        });
        entered || clicked
    }
}

/// The source field's id: where keyboard focus enters the Dataset panel.
pub fn source_field_id() -> egui::Id {
    egui::Id::unique("dataset_source_field")
}

/// The source field, `width` wide; whether Enter submitted it.
fn source_field(ui: &mut egui::Ui, target: &mut String, width: f32) -> bool {
    let edit = egui::TextEdit::singleline(target)
        .id(source_field_id())
        .hint_text(tr(DatasetKey::TargetPathHint));
    let response = ui.add_sized([width, 22.0], edit);
    response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

/// The Load button, an hourglass while `loading`; whether it was clicked.
fn load_button(ui: &mut egui::Ui, loading: bool) -> bool {
    let (icon, text) = if loading {
        (Icon::Hourglass, tr(CommonKey::Loading))
    } else {
        (Icon::DropTray, tr(DatasetKey::Load))
    };
    ui.add_enabled(!loading, |ui: &mut egui::Ui| ui.icon_button(icon, text))
        .clicked()
}

fn show_intake_actions(app: &mut OctantApp, ui: &mut egui::Ui, has_input: bool) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .icon_button(Icon::Gallery, tr(DatasetKey::GalleryEllipsis))
            .clicked()
        {
            app.ui.layout.show_gallery_window = true;
        }

        let samples_btn = ui.icon_button(Icon::FolderOpen, tr(DatasetKey::SampleDatasets));
        egui::Popup::from_toggle_button_response(&samples_btn)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .show(|ui| {
                for (label, url, kind) in SAMPLE_PRESETS {
                    if ui.button(tr(label)).clicked() {
                        app.selected.store_target = url.to_string();
                        app.submit_or_activate_source(url, kind);
                    }
                }
            });

        #[cfg(target_arch = "wasm32")]
        {
            if ui
                .icon_button(Icon::Folder, tr(DatasetKey::OpenFolder))
                .clicked()
            {
                let ctx = ui.ctx().clone();
                crate::data::backends::local::pick_folder(move || ctx.request_repaint());
            }
            if ui
                .icon_button(Icon::Dataset, tr(DatasetKey::OpenFile))
                .clicked()
            {
                let ctx = ui.ctx().clone();
                crate::data::backends::local::pick_file(move || ctx.request_repaint());
            }
        }

        if has_input && ui.button(tr(DatasetKey::Clear)).clicked() {
            app.selected.store_target.clear();
        }
    });
}
