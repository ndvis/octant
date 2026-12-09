//! Answers for the voice bar's speaker and its conversation panel: what is
//! spoken and written is the same text, one sentence per line with numbers
//! rounded. Descriptions and summaries are read as they come (`read_now`);
//! their shorter version stops after a variable's first [`SPOKEN_ATTRIBUTES`]
//! (or before attributes in a view summary), while the rest stays in `text`
//! for the panel and for Read all attributes.

use super::Done;
use super::answer::done_text;
use super::card::{speakable_name, spoken_attributes, spoken_unit};
use super::outcome::VariableCard;
use crate::i18n::{PlaybackKey, filled, number::localize_string, tr};
use crate::ui::voice_bar::Answer;

/// Attributes read when Read all attributes is off.
const SPOKEN_ATTRIBUTES: usize = 3;
/// Significant digits a number is read with.
const DIGITS: i32 = 4;

/// `done` for the speaker and the conversation panel.
pub(super) fn answer(done: &Done) -> Answer {
    if let Some((text, short_len)) = spoken_parts(done) {
        Answer {
            text,
            short_len,
            read_now: true,
        }
    } else {
        let text = done_text(done);
        let short_len = text.len();
        Answer {
            text,
            short_len,
            read_now: false,
        }
    }
}

/// Full text and the byte length of its shorter prefix for descriptions and
/// summaries; `None` for other outcomes, read as their line.
fn spoken_parts(done: &Done) -> Option<(String, usize)> {
    let (base, rest) = match done {
        Done::DatasetShown {
            name,
            variables,
            entries,
        } => dataset_parts(name, *variables, entries),
        Done::VariableShown {
            name,
            long_name,
            units,
            dims,
            card,
        } => variable_parts(name, long_name.as_deref(), units.as_deref(), dims, card),
        // A summary reads the variable's attributes only when all are asked
        // for.
        Done::ViewShown {
            variable,
            plot_type,
            card,
            ..
        } => view_parts(done, variable, plot_type.display_name(), card),
        _ => return None,
    };
    Some(join_split(&base, &rest))
}

fn dataset_parts(name: &str, variables: usize, entries: &[String]) -> (Vec<String>, Vec<String>) {
    let line = filled(
        tr(PlaybackKey::VoiceDatasetSummary),
        &[&speakable_name(name), &variables],
    );
    let list = (!entries.is_empty()).then(|| {
        entries
            .iter()
            .map(|e| speakable_name(e))
            .collect::<Vec<_>>()
            .join(", ")
    });
    (std::iter::once(line).chain(list).collect(), Vec::new())
}

fn variable_parts(
    name: &str,
    long_name: Option<&str>,
    units: Option<&str>,
    dims: &[super::ask::DimSummary],
    card: &VariableCard,
) -> (Vec<String>, Vec<String>) {
    let title = variable_title(name, long_name, units);
    let dims = dims.iter().map(|d| {
        let dim_name = speakable_name(&d.name);
        match d.size {
            0 | 1 => format!("{dim_name}: {}", d.first),
            n => filled(
                tr(PlaybackKey::VoiceSpokenDim),
                &[&dim_name, &n, &d.first, &d.last],
            ),
        }
    });
    let (first, more) = split_attributes(card, SPOKEN_ATTRIBUTES);
    let base = std::iter::once(title).chain(dims).chain(first).collect();
    (base, more)
}

fn view_parts(
    done: &Done,
    variable: &str,
    plot_name: &str,
    card: &VariableCard,
) -> (Vec<String>, Vec<String>) {
    let head = filled(
        tr(PlaybackKey::VoiceViewSummary),
        &[&speakable_name(variable), &plot_name],
    );
    let base = std::iter::once(head)
        .chain(view_lines_formatted(done, true))
        .collect();
    let (_, more) = split_attributes(card, 0);
    (base, more)
}

/// Joins `base` and `rest` as sentences, one per line, returning the full
/// text and the byte length of the `base` prefix.
fn join_split(base: &[String], rest: &[String]) -> (String, usize) {
    let format = |items: &[String]| {
        items
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(sentence)
            .collect::<Vec<_>>()
            .join("\n")
    };
    let head = format(base);
    let tail = format(rest);
    let short_len = head.len();
    if tail.is_empty() {
        (head, short_len)
    } else if head.is_empty() {
        (tail, 0)
    } else {
        (format!("{head}\n{tail}"), short_len)
    }
}

/// Variable title for the speaker: `long_name` if available else `name`,
/// followed by `units` when present, expanded for speech.
fn variable_title(name: &str, long_name: Option<&str>, units: Option<&str>) -> String {
    let label = long_name
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| speakable_name(name));
    let units = units.map(spoken_unit).filter(|u| !u.is_empty());
    [Some(label), units]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
}

/// What a summary says beyond its line, one per line: the plot's step and
/// where it slices, the values seen with their units, its colormap,
/// overlays and the variable staged (none for other outcomes).
pub(super) fn view_lines(done: &Done) -> Vec<String> {
    view_lines_formatted(done, false)
}

fn view_lines_formatted(done: &Done, spoken: bool) -> Vec<String> {
    let Done::ViewShown {
        step,
        slice,
        units,
        values,
        colormap,
        overlays,
        staged,
        ..
    } = done
    else {
        return Vec::new();
    };
    let clean = |s: &str| {
        if spoken {
            speakable_name(s)
        } else {
            s.to_string()
        }
    };
    let at = step.iter().chain(slice);
    let at = at.map(|(dim, value)| filled(tr(PlaybackKey::VoiceDidSetDim), &[&clean(dim), value]));
    let values = values.map(|(lo, hi)| {
        let range = filled(tr(PlaybackKey::VoiceValues), &[&number(lo), &number(hi)]);
        units
            .as_ref()
            .map(|u| {
                if spoken {
                    spoken_unit(u)
                } else {
                    u.to_string()
                }
            })
            .filter(|u| !u.is_empty())
            .map_or_else(|| range.clone(), |u| format!("{range} {u}"))
    });
    let colormap = filled(tr(PlaybackKey::VoiceDidColormap), &[&clean(colormap)]);
    let overlays = (*overlays > 0).then(|| filled(tr(PlaybackKey::VoiceOverlayCount), &[overlays]));
    let staged = staged
        .iter()
        .map(|s| filled(tr(PlaybackKey::VoiceStaged), &[&clean(s)]));
    at.chain(values)
        .chain(std::iter::once(colormap))
        .chain(overlays)
        .chain(staged)
        .collect()
}

/// `card`'s people-facing attributes split into the first `first_count`
/// (spoken in the shorter version) and the remainder. Long comma-separated
/// `classes` lists use `. ` between entries so the speaker chunks them with
/// natural pauses.
fn split_attributes(card: &VariableCard, first_count: usize) -> (Vec<String>, Vec<String>) {
    let mut all: Vec<String> = spoken_attributes(card)
        .into_iter()
        .map(|(k, v)| {
            let value = if k == "classes" {
                v.replace(", ", ". ")
            } else {
                v.to_string()
            };
            format!("{}: {value}", speakable_name(k))
        })
        .collect();
    let split = first_count.min(all.len());
    let rest = all.split_off(split);
    (all, rest)
}

/// `text` ended as a sentence.
fn sentence(text: &str) -> String {
    let text = text.trim();
    if text.ends_with(['.', '!', '?', '。']) {
        text.to_string()
    } else {
        format!("{text}.")
    }
}

/// `v` with [`DIGITS`] significant digits, trailing zeros dropped, in the UI
/// language's decimal separator.
fn number(v: f32) -> String {
    if v == 0.0 || !v.is_finite() {
        return localize_string(format!("{v}"));
    }
    let magnitude = v.abs().log10().floor() as i32;
    let decimals = usize::try_from(DIGITS - 1 - magnitude).unwrap_or(0).min(8);
    let text = format!("{v:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    };
    localize_string(text)
}

#[cfg(test)]
#[path = "spoken_tests.rs"]
mod tests;
