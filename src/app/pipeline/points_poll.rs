//! Takes the replies of the base layer's point jobs into its state.

use std::collections::HashMap;

use crate::app::OctantApp;
use crate::app::layers::points_state::{PointsState, PointsWant};
use crate::data::notice::Severity;
use crate::data::points::{BatchColorUpdate, BatchColumnUpdate, PointRefinement};
use crate::data::points_job::PointReply;
use crate::i18n::{DatasetKey, NoticesKey, tr};

use super::points_color::{color_range, is_empty_direct_rgb};

/// What a reply asks of the rest of the app.
#[derive(Default)]
struct Effects {
    /// The colour attribute whose range and RGB to check.
    recolor: Option<String>,
    failed: Option<String>,
}

impl OctantApp {
    /// Applies every reply that arrived since the last frame.
    pub(super) fn poll_point_replies(&mut self) {
        let Some(state) = self.layers.base.data.scattered.as_mut() else {
            return;
        };
        let mut effects = Effects::default();
        while let Ok(reply) = state.rx.try_recv() {
            apply_reply(state, reply, &mut effects);
        }
        if let Some(error) = effects.failed {
            self.notify(Severity::Error, tr(DatasetKey::FormatLasShort), error);
        }
        let Some(var) = effects.recolor else {
            return;
        };
        // The colorbar names the attribute and takes its colormap kind.
        self.apply_point_variable_style(&var);
        let Some(state) = self.layers.base.data.scattered.as_ref() else {
            return;
        };
        let range = color_range(&state.batches, &var);
        if is_empty_direct_rgb(&state.batches, &var) {
            let detail = tr(NoticesKey::PointsWithoutRgb);
            self.notify(Severity::Warning, tr(DatasetKey::FormatLasShort), detail);
        }
        if let Some((lo, hi, categorical)) = range {
            self.layers.base.color.set_range(lo, hi, false);
            self.layers.base.color.categorical = categorical;
        }
    }
}

fn apply_reply(state: &mut PointsState, reply: PointReply, effects: &mut Effects) {
    match reply {
        PointReply::Initial {
            fields,
            budget,
            bounds,
            total_points,
            batches,
        } => {
            effects.recolor = Some(fields.color.clone());
            state.loaded = Some(PointsWant { fields, budget });
            (state.bbox_min, state.bbox_max) = bounds;
            state.total_points = total_points;
            apply_initial(state, batches);
        }
        PointReply::Color { var, updates } => {
            apply_colors(state, &updates);
            if let Some(loaded) = state.loaded.as_mut() {
                loaded.fields.color.clone_from(&var);
            }
            state.pending_color_updates =
                Some(updates.into_iter().map(|(id, c, _)| (id, c)).collect());
            effects.recolor = Some(var);
            finished(state);
        }
        PointReply::Size { var, updates } => apply_size_reply(state, var, updates),
        PointReply::Refined(delta) => {
            apply_refinement(state, &delta);
            // A capped step leaves nodes of this view to load: refine again until a step
            // adds none, so the view settles fully refined.
            if !delta.added.is_empty() {
                state.last_refine_view = None;
            }
            state.pending_delta = Some(delta);
            finished(state);
        }
        PointReply::Details {
            batch,
            index,
            details,
        } => apply_details(state, (batch, index), details),
        PointReply::Failed(error) => {
            apply_failure(state);
            effects.failed = Some(error);
        }
    }
}

/// A failed job: its settings are not asked for again, unless it was a refine, which runs for
/// the loaded settings and never blocks them (`last_refine_view` keeps the view from retrying).
fn apply_failure(state: &mut PointsState) {
    let in_flight = state.in_flight.take();
    if let Some(w) = in_flight.filter(|w| state.loaded.as_ref() != Some(w)) {
        state.failed = Some(w);
    }
    state.is_loading = false;
}

/// A size column arrived: it is the loaded size from now on.
fn apply_size_reply(state: &mut PointsState, var: String, updates: Vec<BatchColumnUpdate>) {
    apply_sizes(state, &updates);
    if let Some(loaded) = state.loaded.as_mut() {
        loaded.fields.size = Some(var);
    }
    state.recompute_size_range();
    state.pending_size_updates = Some(Some(updates));
    finished(state);
}

/// The hovered point's details, unless the hover moved on.
fn apply_details(
    state: &mut PointsState,
    key: (u64, usize),
    details: Result<Box<crate::data::points_details::PointHoverDetails>, String>,
) {
    let details = details.inspect_err(|e| log::warn!("Point details unavailable: {e}"));
    if let Some((hovered, slot)) = state.hover.as_mut()
        && *hovered == key
    {
        *slot = details.ok();
    }
}

/// The first batches replace every loaded one.
fn apply_initial(state: &mut PointsState, batches: Vec<crate::data::points::PointBatch>) {
    state.loaded_ids = batches.iter().map(|b| b.id).collect();
    state.batches = batches;
    state.recount_density();
    state.recompute_size_range();
    state.gpu_needs_full_upload = true;
    state.last_refine_view = None;
    state.hover = None;
    finished(state);
}

/// A load answered: the next may start, and earlier failures no longer hold it.
fn finished(state: &mut PointsState) {
    state.is_loading = false;
    state.in_flight = None;
    state.failed = None;
}

/// Positions of the loaded batches by id.
fn index_of(state: &PointsState) -> HashMap<u64, usize> {
    (state.batches.iter().enumerate())
        .map(|(i, b)| (b.id, i))
        .collect()
}

fn apply_colors(state: &mut PointsState, updates: &[BatchColorUpdate]) {
    let index = index_of(state);
    for (id, column, origin) in updates {
        if let Some(batch) = index.get(id).and_then(|&i| state.batches.get_mut(i)) {
            batch.color = column.clone();
            batch.value_origin = *origin;
        }
    }
}

fn apply_sizes(state: &mut PointsState, updates: &[BatchColumnUpdate]) {
    let index = index_of(state);
    for (id, column) in updates {
        if let Some(batch) = index.get(id).and_then(|&i| state.batches.get_mut(i)) {
            batch.size = Some(column.clone());
        }
    }
}

/// Drops `delta`'s evicted batches and adds its new ones, keeping the density grid in step.
fn apply_refinement(state: &mut PointsState, delta: &PointRefinement) {
    if !delta.evicted_ids.is_empty() {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut state.batches)
            .into_iter()
            .partition(|b| delta.evicted_ids.contains(&b.id));
        state.batches = kept;
        for b in &gone {
            state.count_batch(b, true);
        }
        for id in &delta.evicted_ids {
            state.loaded_ids.remove(id);
        }
    }
    for b in &delta.added {
        if state.loaded_ids.insert(b.id) {
            state.count_batch(b, false);
            state.batches.push(b.clone());
        }
    }
}
