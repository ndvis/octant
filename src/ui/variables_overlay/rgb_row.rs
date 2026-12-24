//! The rows above the variable list that combine three matching variables as
//! red, green and blue and list the combinations, and the variables that match.

use std::sync::Arc;

use super::nav::{SearchJump, base_id};
use super::row::{RowKind, allocate_row, paint_row};
use crate::app::OctantApp;
use crate::app::layers::LevelChoice;
use crate::data::metadata::rgb::{rgb_name, rgb_parts};
use crate::i18n::{ColormapKey, SettingsKey, tr};
use crate::ui::hover::visible_color;
use crate::ui::icons::{Icon, IconSize, ToolbarButton};
use crate::ui::keyboard::focus as key_focus;
use crate::ui::temp_cache;
use crate::utils::stack_str;
use egui::Key;

/// What combined variables are called, in every language.
pub(crate) const RGB_LABEL: &str = "RGB";

/// The staged dataset's variables that can be combined, grouped by grid,
/// found once per dataset.
pub(crate) fn rgb_groups(app: &OctantApp, ctx: &egui::Context) -> Arc<Vec<Vec<usize>>> {
    let meta = app.selected.metadata.as_ref();
    let key = app.staged_dataset_key();
    temp_cache::cached(ctx, egui::Id::unique("rgb_groups"), key, || {
        Arc::new(meta.map(|m| m.rgb_groups()).unwrap_or_default())
    })
}

/// The combined variables' rows, while any variables match: one that adds a
/// combination ([`new_picks`]), then one per listed combination, which stages
/// it, with a button that deletes it. Down in the search field (`jump`)
/// reaches them before the list; the jump left for the list.
pub(super) fn show(
    ui: &mut egui::Ui,
    app: &mut OctantApp,
    search_id: egui::Id,
    jump: Option<SearchJump>,
) -> Option<SearchJump> {
    let groups = rgb_groups(app, ui.ctx());
    if groups.is_empty() {
        return jump;
    }
    let jump = move_focus(ui, app.rgb_rasters().len() + 1, search_id, jump);
    let add = allocate_row(ui, rgb_row_id(0));
    paint_row(ui, &add, RowKind::Add, RGB_LABEL, "", false);
    let added = add.clicked();
    add.on_hover_text(tr(SettingsKey::RgbCompositeHover));

    let staged = app.selected.variable_info().map_or("", |v| &v.name);
    let mut asked = None;
    for (i, name) in app.rgb_rasters().iter().enumerate() {
        let id = rgb_row_id(i + 1);
        if let Some(ask) = raster_row(ui, id, name, name == staged) {
            asked = Some((ask, name.clone()));
        }
    }
    if added {
        let idx = new_picks(app, &groups).and_then(|picks| app.combine_rgb(picks));
        select(app, idx);
    }
    match asked {
        Some((Ask::Stage, name)) => {
            let idx = app.combine_named(&name);
            select(app, idx);
        }
        Some((Ask::Delete, name)) => delete(app, &name),
        None => {}
    }
    jump
}

fn select(app: &mut OctantApp, idx: Option<usize>) {
    if let Some(idx) = idx {
        super::apply_selection(app, idx, LevelChoice::Auto);
    }
}

/// Deletes the combination `name`; its red variable is staged in its place if it was staged.
fn delete(app: &mut OctantApp, name: &str) {
    app.delete_rgb(name);
    let staged = app.selected.variable_info();
    if staged.is_some_and(|v| v.name == name) {
        let idx = red_index(app, name);
        select(app, idx);
    }
}

/// The index of the staged dataset's variable shown as red in `name`.
fn red_index(app: &OctantApp, name: &str) -> Option<usize> {
    let [red, ..] = app.selected.metadata.as_ref()?.rgb_part_indices(name)?;
    Some(red)
}

/// The id of the row that adds a combination (0), else of a listed one.
pub(super) fn rgb_row_id(row: usize) -> egui::Id {
    base_id().with(("rgb_raster", row))
}

/// Moves the focus between the `rows` above the list, the search field over
/// them and the list below; the jump left for the list.
fn move_focus(
    ui: &egui::Ui,
    rows: usize,
    search_id: egui::Id,
    jump: Option<SearchJump>,
) -> Option<SearchJump> {
    let ctx = ui.ctx();
    if jump == Some(SearchJump::FirstRow) {
        key_focus::request(ctx, rgb_row_id(0));
        return None;
    }
    let focused = ctx.memory(|m| m.focused());
    let keys = [Key::ArrowDown, Key::ArrowUp, Key::Escape];
    let at = focused.and_then(|id| (0..rows).find(|&row| rgb_row_id(row) == id));
    let (Some(at), Some(key)) = (at, key_focus::pressed(ctx, keys)) else {
        return jump;
    };
    match key_focus::step_index(key, at, rows) {
        Some(row) => key_focus::request(ctx, rgb_row_id(row)),
        None if key == Key::ArrowDown => return Some(SearchJump::FirstRow),
        None => key_focus::request(ctx, search_id),
    }
    None
}

/// What a listed combination's row asks for.
enum Ask {
    Stage,
    Delete,
}

fn raster_row(ui: &mut egui::Ui, id: egui::Id, name: &str, staged: bool) -> Option<Ask> {
    let mut ask = None;
    let trash = ToolbarButton::new(Icon::Trash, tr(ColormapKey::Delete))
        .compact(true)
        .icon_size(IconSize::Sm);
    let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        if ui.push_id(id, |ui| ui.add(trash)).inner.clicked() {
            ask = Some(Ask::Delete);
        }
        let row = allocate_row(ui, id);
        let mut buf = [0; 160];
        paint_row(
            ui,
            &row,
            RowKind::Variable,
            raster_title(&mut buf, name),
            "",
            staged,
        );
        if row.clicked() {
            ask = Some(Ask::Stage);
        }
        row.on_hover_text(name);
    });
    ask
}

/// A combination's parts without their folders, the start they share said
/// once: `Nadir_I3, I2, I1`.
fn raster_title<'a>(buf: &'a mut [u8], name: &str) -> &'a str {
    let leaves = rgb_parts(name).map(|parts| {
        parts.map(|p| {
            let clean = p.trim_matches('/');
            clean.rsplit('/').next().unwrap_or(clean)
        })
    });
    let Some([r, g, b]) = leaves else {
        return "";
    };
    let same = r.char_indices().zip(g.chars().zip(b.chars()));
    let shared = same.take_while(|((_, r), (g, b))| r == g && r == b);
    let words = shared.filter(|((_, c), _)| matches!(c, '_' | '-' | ' ' | '.'));
    let cut = words.last().map_or(0, |((i, _), _)| i + 1);
    stack_str(buf, format_args!("{r}, {}, {}", &g[cut..], &b[cut..]))
}

/// The variables a new combination starts from: [`first_picks`], else the
/// first three of their group, from its red one on, not combined yet.
fn new_picks(app: &OctantApp, groups: &[Vec<usize>]) -> Option<[usize; 3]> {
    let variables = &app.selected.metadata.as_ref()?.variables;
    let listed = |picks: &[usize; 3]| {
        let name = rgb_name(picks.map(|i| variables.get(i).map_or("", |v| v.name.as_str())));
        app.rgb_rasters().contains(&name)
    };
    let first = first_picks(app, groups)?;
    let mut group = groups.iter().find(|g| g.contains(&first[0]))?.clone();
    let red = group.iter().position(|&i| i == first[0])?;
    group.rotate_left(red);
    let group = &group;
    let triples = group.iter().flat_map(|&r| {
        group
            .iter()
            .flat_map(move |&g| group.iter().map(move |&b| [r, g, b]))
    });
    // All different, unless there are only two to pick from.
    let distinct = |[r, g, b]: &[usize; 3]| group.len() < 3 || (r != g && g != b && b != r);
    std::iter::once(first)
        .chain(triples.filter(distinct))
        .find(|picks| !listed(picks))
}

/// The variables combined first: of the staged variable's group (a
/// combination's: its red one's), else the largest, those named red, green
/// and blue, else three in a row from the staged one (the last repeated in a
/// group of two).
fn first_picks(app: &OctantApp, groups: &[Vec<usize>]) -> Option<[usize; 3]> {
    let variables = &app.selected.metadata.as_ref()?.variables;
    let staged = app.selected.variable_info();
    let staged = staged
        .and_then(|v| red_index(app, &v.name))
        .unwrap_or(app.selected.variable_idx);
    let group = (groups.iter())
        .find(|g| g.contains(&staged))
        .or_else(|| groups.iter().rev().max_by_key(|g| g.len()))?;
    let named = [0, 1, 2].map(|color| {
        group.iter().copied().find(|&i| {
            let Some(var) = variables.get(i) else {
                return false;
            };
            let long_name = var.long_name.as_deref();
            visible_color(var.leaf_name()).or_else(|| visible_color(long_name?)) == Some(color)
        })
    });
    if let [Some(r), Some(g), Some(b)] = named {
        return Some([r, g, b]);
    }
    let last = group.len().checked_sub(1)?;
    let at = group.iter().position(|&i| i == staged);
    let from = at.unwrap_or(0).min(last.saturating_sub(2));
    Some([0, 1, 2].map(|i| group[(from + i).min(last)]))
}
