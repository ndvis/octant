//! A combined variable's band picker: the variables on its grid in the
//! folders the Variables panel lists them in, under a search field.

use std::sync::Arc;

use super::body::draw_matches;
use super::item::MAX_ITEMS_PER_LEVEL;
use super::nav::{self, TreeScope};
use super::row::row_width;
use super::search_jump;
use super::tree::VariableTreeContext;
use crate::app::OctantApp;
use crate::data::{DatasetMetadata, VariableInfo, VariableTreeGroup};
use crate::i18n::{VariablesKey, tr};
use crate::ui::icons::UiIconExt;
use crate::ui::temp_cache;

/// Room left around the picker on a small screen.
const SCREEN_MARGIN: f32 = 32.0;
/// Tallest the picker gets before its tree scrolls.
const MAX_HEIGHT: f32 = 360.0;
/// Widest part of a row its long name asks for.
const MAX_DETAIL: usize = 24;

/// Draws the picker of the variables `group` (sorted), `current` picked, in
/// an open popup as wide as its rows need, `min_width` at least; returns a
/// newly picked variable. It opens with an empty, focused search and the
/// folders down to `current` open.
pub(crate) fn show_picker(
    ui: &mut egui::Ui,
    app: &mut OctantApp,
    group: &[usize],
    current: usize,
    min_width: f32,
) -> Option<usize> {
    let opened = just_opened(ui);
    let metadata = app.selected.metadata.as_ref()?;
    let grid = (app.staged_dataset_key(), group.first().copied());
    let whole = whole_tree(ui, metadata, group, grid);
    let (whole, width) = &*whole;
    let screen = ui.ctx().content_rect().size() - egui::Vec2::splat(SCREEN_MARGIN);
    ui.set_width(width.max(min_width).min(screen.x));
    // The popup lends its last size: open up, so the tree grows back.
    ui.set_max_height(MAX_HEIGHT.min(screen.y));
    let text = &mut app.ui.layout.band_search;
    if opened {
        text.clear();
        let path = metadata.variables.get(current)?.display_group();
        nav::reveal(ui.ctx(), path.trim_matches('/'), TreeScope::picker(false));
    }
    let search = ui.search_field_response(text, tr(VariablesKey::SearchVariables), None);
    if opened {
        search.request_focus();
    }
    let query = text.trim();

    let key = temp_cache::hash_key((grid, query));
    let found = temp_cache::cached(ui.ctx(), egui::Id::unique("band_picker_found"), key, || {
        whole.filter(query, &metadata.variables).map(Arc::new)
    });
    let mut tree = VariableTreeContext {
        variables: &metadata.variables,
        selected_idx: current,
        selected_level: Default::default(),
        scope: TreeScope::picker(!query.is_empty()),
        newly_selected: None,
        search_id: search.id,
        search_jump: search_jump(ui, &search),
    };
    egui::ScrollArea::vertical()
        .show(ui, |ui| {
            draw_matches(ui, found.as_deref(), query, &mut tree)
        })
        .inner
        .map(|(idx, _)| idx)
}

/// The tree of the variables `group` and the width it needs, made once per
/// `grid`.
fn whole_tree(
    ui: &egui::Ui,
    metadata: &DatasetMetadata,
    group: &[usize],
    grid: (u64, Option<usize>),
) -> Arc<(VariableTreeGroup, f32)> {
    let id = egui::Id::unique("band_picker_tree");
    temp_cache::cached(ui.ctx(), id, grid, || {
        let mut tree = metadata.build_variable_tree();
        tree.retain(&|idx| group.binary_search(&idx).is_ok());
        tree.compact();
        let width = tree_width(ui, &tree, &metadata.variables);
        Arc::new((tree, width))
    })
}

/// The width at which every row of `tree` shows its name.
fn tree_width(ui: &egui::Ui, tree: &VariableTreeGroup, variables: &[VariableInfo]) -> f32 {
    let variables_w = (tree.variable_indices.iter())
        .take(MAX_ITEMS_PER_LEVEL)
        .filter_map(|&idx| variables.get(idx))
        .map(|v| {
            let detail = long_name(v);
            let end = detail.char_indices().nth(MAX_DETAIL);
            let detail = &detail[..end.map_or(detail.len(), |(i, _)| i)];
            row_width(ui, v.display_name(), detail)
        });
    let folders_w = tree.subgroups.iter().take(MAX_ITEMS_PER_LEVEL).map(|g| {
        let inside = ui.spacing().indent + tree_width(ui, g, variables);
        row_width(ui, g.display_name(), "000").max(inside)
    });
    variables_w.chain(folders_w).fold(0.0, f32::max)
}

/// What tells bands apart beside their names (a GeoTIFF's `Red`): the long
/// name, empty when it repeats the name.
pub(crate) fn long_name(var: &VariableInfo) -> &str {
    let long_name = var.long_name.as_deref().unwrap_or("");
    if long_name == var.display_name() {
        return "";
    }
    long_name
}

/// Whether the popup drawn into `ui` was not drawn last frame.
fn just_opened(ui: &egui::Ui) -> bool {
    let now = ui.ctx().cumulative_frame_nr();
    let id = ui.scope_id().with("drawn");
    let last = ui.data_mut(|d| {
        let last = d.get_temp::<u64>(id);
        d.insert_temp(id, now);
        last
    });
    last.is_none_or(|last| last + 1 < now)
}
