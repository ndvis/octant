//! Answers for the voice bar's speaker: as its conversation panel shows them
//! (the line, the detail and every attribute) and as read aloud, in
//! sentences with numbers rounded. Descriptions and summaries are read as
//! they come (`read_now`). Each is worded twice: with a variable's first
//! [`SPOKEN_ATTRIBUTES`], then a pointer to the panel, and with every one,
//! for the panel's Read all attributes to choose at once.

use super::Done;
use super::answer::{done_detail, done_text};
use super::outcome::VariableCard;
use crate::i18n::{PlaybackKey, filled, number::localize_string, tr};
use crate::ui::voice_bar::Answer;

/// Attributes read when not every one is asked for.
const SPOKEN_ATTRIBUTES: usize = 3;
/// Attributes read at most.
const MOST_ATTRIBUTES: usize = 12;
/// Significant digits a number is read with.
const DIGITS: i32 = 4;

/// `done` for the speaker, read with a variable's first attributes and with
/// every one (up to [`MOST_ATTRIBUTES`]).
pub(super) fn answer(done: &Done) -> Answer {
    let line = done_text(done);
    let detail = done_detail(done);
    let card = match done {
        Done::VariableShown { card, .. } | Done::ViewShown { card, .. } => Some(card),
        _ => None,
    };
    let (fields, attributes) = card.map_or((&[][..], &[][..]), |c| {
        (c.lines.as_slice(), c.attributes.as_slice())
    });
    // The card's top fields first, as the Dimensions panel shows them.
    let shown = std::iter::once(line.clone())
        .chain(fields.iter().cloned())
        .chain(detail)
        .chain(attributes.iter().map(|(k, v)| format!("{k}: {v}")))
        .collect::<Vec<_>>()
        .join("\n");
    let spoken = spoken_text(done, false);
    let spoken_all = spoken_text(done, true);
    Answer {
        shown,
        read_now: spoken.is_some(),
        spoken: spoken.unwrap_or_else(|| line.clone()),
        spoken_all: spoken_all.unwrap_or(line),
    }
}

/// `done` in sentences, for descriptions and summaries; `None` for the rest,
/// read as their line.
fn spoken_text(done: &Done, all_attributes: bool) -> Option<String> {
    let sentences: Vec<String> = match done {
        Done::DatasetShown { entries, .. } => {
            let line = done_text(done);
            std::iter::once(line)
                .chain(entries.first().map(|_| entries.join(", ")))
                .collect()
        }
        Done::VariableShown {
            name,
            long_name,
            units,
            dims,
            card,
        } => {
            let title = [Some(name.as_str()), long_name.as_deref(), units.as_deref()];
            let title = title.into_iter().flatten().collect::<Vec<_>>().join(", ");
            let dims = dims.iter().map(|d| match d.size {
                0 | 1 => format!("{}: {}", d.name, d.first),
                n => filled(
                    tr(PlaybackKey::VoiceSpokenDim),
                    &[&d.name, &n, &d.first, &d.last],
                ),
            });
            let most = if all_attributes {
                MOST_ATTRIBUTES
            } else {
                SPOKEN_ATTRIBUTES
            };
            let attributes = attribute_sentences(card, most);
            std::iter::once(title)
                .chain(dims)
                .chain(attributes)
                .collect()
        }
        // A summary reads the variable's attributes only when all are asked
        // for.
        Done::ViewShown { card, .. } => {
            let most = if all_attributes { MOST_ATTRIBUTES } else { 0 };
            std::iter::once(done_text(done))
                .chain(view_lines(done))
                .chain(attribute_sentences(card, most))
                .collect()
        }
        _ => return None,
    };
    Some(
        sentences
            .iter()
            .map(|s| sentence(s))
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// What a summary says beyond its line, one per line: the plot's step and
/// where it slices, the values seen with their units, its colormap,
/// overlays and the variable staged (none for other outcomes).
pub(super) fn view_lines(done: &Done) -> Vec<String> {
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
    let at = step.iter().chain(slice);
    let at = at.map(|(dim, value)| filled(tr(PlaybackKey::VoiceDidSetDim), &[dim, value]));
    let values = values.map(|(lo, hi)| {
        let range = filled(tr(PlaybackKey::VoiceValues), &[&number(lo), &number(hi)]);
        units
            .as_ref()
            .map_or_else(|| range.clone(), |u| format!("{range} {u}"))
    });
    let colormap = filled(tr(PlaybackKey::VoiceDidColormap), &[colormap]);
    let overlays = (*overlays > 0).then(|| filled(tr(PlaybackKey::VoiceOverlayCount), &[overlays]));
    let staged = staged
        .iter()
        .map(|s| filled(tr(PlaybackKey::VoiceStaged), &[s]));
    at.chain(values)
        .chain(std::iter::once(colormap))
        .chain(overlays)
        .chain(staged)
        .collect()
}

/// The first `most` of `card`'s attributes meant for people, each as said,
/// then a pointer to the conversation panel when some were left.
fn attribute_sentences(card: &VariableCard, most: usize) -> Vec<String> {
    let attributes = super::card::spoken_attributes(card);
    let read = attributes.iter().take(most);
    let read = read.map(|(k, v)| format!("{}: {v}", k.replace('_', " ")));
    let more = (attributes.len() > most).then(|| tr(PlaybackKey::VoiceSeeMore).to_string());
    read.chain(more).collect()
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
