//! The Dataset panel's format for a typed address: the one the address
//! names, shown as a chip, and the select that overrides it, shown only when
//! asked for, when the address names no format, or after opening failed.

use crate::app::{Format, OctantApp, ProceduralKind};
use crate::i18n::{DatasetKey, tr};
use crate::ui::flow_row;
use crate::ui::icons::{Icon, IconSize, UiIconExt};

/// The formats an address can be opened as; generated data opens from its
/// samples and `procedural://` addresses.
pub(super) const FORMAT_OPTIONS: [Format; 6] = [
    Format::Zarr,
    Format::Icechunk,
    Format::GeoTiff,
    Format::NetCdf,
    Format::Grib,
    Format::Las,
];

/// Width of the format select, whatever format it shows.
const FORMAT_SELECT_W: f32 = 160.0;

/// The format chosen in the Dataset panel, and whether its select shows.
#[derive(Clone, Debug, Default)]
pub struct FormatPick {
    /// The format chosen and the address it was chosen for: it holds only
    /// while that address is typed.
    pub chosen: Option<(String, Format)>,
    /// The address the select shows for, in place of the chip: opened by
    /// the chip or a failed open, it closes when another address is typed.
    pub open: Option<String>,
}

impl FormatPick {
    /// The format chosen for `target`, if any.
    pub fn for_target(&self, target: &str) -> Option<Format> {
        let target = target.trim();
        (self.chosen.as_ref())
            .filter(|(chosen_for, _)| chosen_for == target)
            .map(|&(_, format)| format)
    }

    /// Shows the select while `target` is typed.
    pub fn open_for(&mut self, target: &str) {
        self.open = Some(target.trim().to_owned());
    }

    /// Whether the select shows for `target`.
    pub fn is_open(&self, target: &str) -> bool {
        self.open.as_deref() == Some(target.trim())
    }
}

/// A format's short name.
pub(super) fn format_label(format: Format) -> DatasetKey {
    match format {
        Format::Zarr => DatasetKey::FormatZarrShort,
        Format::Icechunk => DatasetKey::FormatIcechunkShort,
        Format::GeoTiff => DatasetKey::FormatGeoTiffShort,
        Format::NetCdf => DatasetKey::FormatNetCdfShort,
        Format::Grib => DatasetKey::FormatGribShort,
        Format::Las => DatasetKey::FormatLasShort,
        Format::Procedural(ProceduralKind::Volume4D) => DatasetKey::FormatVolume4DShort,
        Format::Procedural(ProceduralKind::Random) => DatasetKey::FormatMatrix2DShort,
    }
}

/// The format the typed address names: worked out when the text changes,
/// not every frame (it may look at the disk).
fn detected_format(ctx: &egui::Context, target: &str) -> Option<Format> {
    let id = egui::Id::unique("dataset_detected_format");
    crate::ui::temp_cache::cached(ctx, id, crate::utils::hash_key(target), || {
        crate::utils::infer_format(target).ok()
    })
}

/// The chip naming the typed address's format, or the select overriding it.
pub(super) fn show_format_pick(app: &mut OctantApp, ui: &mut egui::Ui) {
    let target = app.selected.store_target.trim();
    if target.is_empty() {
        return;
    }
    let detected = detected_format(ui.ctx(), target);
    let pick = &mut app.ui.layout.format_pick;
    let chosen = pick.for_target(target);
    if let (Some(format), None, false) = (detected, chosen, pick.is_open(target)) {
        ui.horizontal(|ui| {
            ui.icon(Icon::Dataset, IconSize::Xs);
            let chip = ui.small_button(tr(format_label(format)));
            if chip
                .on_hover_text(tr(DatasetKey::FormatChangeHover))
                .clicked()
            {
                pick.open_for(target);
            }
        });
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.icon(Icon::Dataset, IconSize::Xs);
        ui.label(egui::RichText::new(tr(DatasetKey::FormatLabel)).weak());
        let shown = chosen.or(detected);
        if let Some(picked) = format_select(ui, shown) {
            pick.chosen = Some((target.to_owned(), picked));
        }
        if (chosen.is_some() || detected.is_some())
            && ui.small_button(tr(DatasetKey::FormatDetect)).clicked()
        {
            *pick = FormatPick::default();
        }
    });
}

/// The format select showing `shown` (unknown when `None`), its name cut to
/// `FORMAT_SELECT_W` (the full name on hover when cut) so a long one never
/// widens the panel; the format picked this frame.
pub(super) fn format_select(ui: &mut egui::Ui, shown: Option<Format>) -> Option<Format> {
    let name = tr(shown.map_or(DatasetKey::FormatUnknown, format_label));
    let cut = format_name_is_cut(ui, name);
    let size = egui::vec2(FORMAT_SELECT_W, ui.spacing().interact_size.y);
    let mut picked = None;
    ui.allocate_ui(size, |ui| {
        let select = egui::ComboBox::from_id_salt("dataset_store_kind_select")
            .width(FORMAT_SELECT_W)
            .truncate()
            .selected_text(name)
            .show_ui(ui, |ui| {
                for format in FORMAT_OPTIONS {
                    let on = shown == Some(format);
                    if ui.selectable_label(on, tr(format_label(format))).clicked() {
                        picked = Some(format);
                    }
                }
            });
        if cut {
            select.response.on_hover_text(name);
        }
    });
    picked
}

/// Whether the format select cuts `name`: wider than its room beside the
/// select's arrow and padding.
fn format_name_is_cut(ui: &egui::Ui, name: &str) -> bool {
    let [name_w] = flow_row::cached_widths(ui, "dataset_format_name", name, |ui| {
        [flow_row::text_width(ui, name, egui::TextStyle::Button)]
    });
    let spacing = ui.spacing();
    let room = FORMAT_SELECT_W
        - spacing.button_padding.x * 2.0
        - spacing.icon_spacing
        - spacing.icon_width;
    name_w > room
}

#[cfg(test)]
mod tests {
    use super::FormatPick;
    use crate::app::{Format, OctantApp};
    use crate::i18n::{NoticesKey as N, tr};

    #[test]
    fn a_chosen_format_holds_only_for_its_address() {
        let pick = FormatPick {
            chosen: Some(("https://x/get?id=4".into(), Format::GeoTiff)),
            open: Some("https://x/get?id=4".into()),
        };
        assert_eq!(
            pick.for_target(" https://x/get?id=4 "),
            Some(Format::GeoTiff)
        );
        assert_eq!(pick.for_target("https://x/other.zarr"), None);
        assert!(pick.is_open(" https://x/get?id=4"));
        assert!(
            !pick.is_open("https://x/other.zarr"),
            "another address shows its chip"
        );
    }

    #[test]
    fn a_typed_address_opens_as_its_own_format_not_the_last_one() {
        let mut app = OctantApp::default();
        assert_eq!(app.selected.format, Format::Zarr);
        app.selected.store_target = "/d/a.nc".into();
        app.submit_typed_source();
        assert_eq!(app.selected.format, Format::NetCdf);

        app.selected.store_target = "/d/raster".into();
        app.ui.layout.format_pick.chosen = Some(("/d/raster".into(), Format::GeoTiff));
        app.submit_typed_source();
        assert_eq!(app.selected.format, Format::GeoTiff);
    }

    #[test]
    fn an_address_naming_no_format_opens_the_select_instead() {
        let mut app = OctantApp::default();
        app.submit_or_activate_source("notes.csv", None);
        assert!(app.ui.layout.format_pick.is_open("notes.csv"));
        assert!(!app.data.is_loading);
        let notices: Vec<_> = (app.ui.toasts.items().iter())
            .map(|t| (t.notice.title.as_str(), t.notice.detail.as_str()))
            .collect();
        assert_eq!(notices, [(tr(N::UnsupportedFile), "notes.csv")]);
    }
}
