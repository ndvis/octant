//! The red, green and blue selects of a staged combined variable.

use crate::app::OctantApp;
use crate::app::layers::LevelChoice;
use crate::data::VariableInfo;
use crate::ui::icons::{Icon, IconSize, IconTone};
use crate::ui::settings::composite_rgb::{RGB_CHANNELS, RGB_LABEL_W};
use crate::ui::variables_overlay::{long_name, rgb_groups, show_picker, stage_variable};
use crate::utils::stack_str;

/// One select per color while `staged` is a combined variable, each opening
/// the tree of the variables on its grid. Another pick changes the listed
/// combination, its dimensions kept; nothing is plotted.
pub(super) fn show(app: &mut OctantApp, ui: &mut egui::Ui, staged: &VariableInfo) {
    let meta = app.selected.metadata.as_ref();
    let Some(shown) = meta.and_then(|m| m.rgb_part_indices(&staged.name)) else {
        return;
    };
    let groups = rgb_groups(app, ui.ctx());
    let Some(group) = groups.iter().find(|group| group.contains(&shown[0])) else {
        return;
    };
    let mut picks = shown;
    for (pick, channel) in picks.iter_mut().zip(RGB_CHANNELS) {
        ui.horizontal(|ui| band_select(ui, app, group, pick, channel));
    }
    if picks != shown
        && let Some(idx) = app.replace_rgb(&staged.name, picks)
    {
        let had_pyramid = staged.stack_base().is_some();
        let levels = variable(app, idx)
            .and_then(|v| v.multiscale.as_ref())
            .map_or(1, |m| m.set.len());
        app.selected.level = match app.selected.level {
            LevelChoice::Pinned(n) if levels > 1 => LevelChoice::Pinned(n.min(levels - 1)),
            LevelChoice::AutoFrom(n) if levels > 1 => LevelChoice::AutoFrom(n.min(levels - 1)),
            _ => LevelChoice::Auto,
        };
        stage_variable(app, idx);
        if had_pyramid
            && let Some(new_var) = variable(app, idx).cloned()
            && new_var.stack_base().is_none()
        {
            crate::app::dimension_defaults::clamp_2d_selection_to_gpu_limits(app, &new_var);
        }
    }
}

/// A color's label and its select: the variable `pick`, whose full name is
/// the tooltip, opening the tree of `group`.
fn band_select(
    ui: &mut egui::Ui,
    app: &mut OctantApp,
    group: &[usize],
    pick: &mut usize,
    (label, color, salt): (&str, egui::Color32, &str),
) {
    let size = [RGB_LABEL_W, ui.spacing().interact_size.y];
    ui.add_sized(
        size,
        egui::Label::new(egui::RichText::new(label).color(color)),
    );
    let mut buf = [0; 160];
    let Some(v) = variable(app, *pick) else {
        return;
    };
    let title = format_args!("{}  {}", v.display_name(), long_name(v));
    let title = stack_str(&mut buf, title);
    let select = select_button(ui, title.trim_end());
    let width = select.rect.width();
    egui::Popup::from_toggle_button_response(&select)
        .id(egui::Id::unique(("band_picker", salt)))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            if let Some(idx) = show_picker(ui, app, group, *pick, width) {
                *pick = idx;
                ui.close();
            }
        });
    if let Some(v) = variable(app, *pick) {
        select.on_hover_text(&v.name);
    }
}

/// A full-width button of `text` with a chevron at its end. Not a `ComboBox`:
/// its own scroll area keeps the height a folded tree left it.
fn select_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let chevron = egui::Atom::paint(egui::Vec2::splat(IconSize::Xs.px()), |ui, args| {
        let color = IconTone::Default.color(ui.visuals());
        Icon::ChevronDown.paint(ui.painter(), args.rect, color, ui.visuals().dark_mode);
    });
    let button = egui::Button::new((text, egui::Atom::grow(), chevron)).truncate();
    ui.add(button.min_size(egui::vec2(ui.available_width(), 0.0)))
}

fn variable(app: &OctantApp, idx: usize) -> Option<&VariableInfo> {
    app.selected.metadata.as_ref()?.variables.get(idx)
}
