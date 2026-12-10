//! The voice prompt: what it gives Whisper, in what order, in every
//! language.

use super::table;
use crate::i18n::Language;

#[test]
fn the_voice_prompt_is_common_verbs_then_colormaps_then_more_after_failures() {
    let sentences = |more: &super::PromptMore| -> Vec<String> {
        let prompt = super::voice_prompt(Language::English, more);
        let words = prompt.trim_end_matches('.').split(". ");
        words.map(str::to_string).collect()
    };
    let common = sentences(&super::PromptMore::default());
    // The table's order: plot is said "plot", next "next" and so on.
    assert_eq!(
        common[..9],
        [
            "Go to", "Open", "Select", "Plot", "Play", "Pause", "Next", "Previous", "Colormap"
        ]
    );
    let plots = [
        "heatmap",
        "line",
        "surface",
        "volume",
        "sphere",
        "point cloud",
        "points",
    ];
    assert_eq!(common[9..16], plots);
    assert_eq!(common[16], "overlay");
    assert_eq!(common[17..], super::COMMON_COLORMAPS);
    let more = super::PromptMore {
        every_verb: true,
        names: vec!["sst".into(), "ssta".into()],
    };
    let every = sentences(&more);
    let verbs = table(Language::English).verbs.len();
    assert_eq!(every[..2], ["sst", "ssta"], "the names first, never cut");
    assert_eq!(every[2..4], ["Hide", "Unhide"]);
    assert_eq!(every[verbs + 2..verbs + 9], plots);
    assert_eq!(every[verbs + 10..], super::COMMON_COLORMAPS);
}

#[test]
fn plot_type_names_in_the_prompt_never_say_1d() {
    let line = |lang| super::plot_type_names(lang).nth(1);
    assert_eq!(line(Language::Spanish), Some("Línea"));
    assert_eq!(line(Language::German), Some("Linie"));
    assert_eq!(line(Language::ChineseSimp), Some("线图"));
    assert_eq!(line(Language::Japanese), Some("ライン"));
    let with_1d: Vec<&str> = Language::ALL
        .iter()
        .flat_map(|&lang| super::plot_type_names(lang))
        .filter(|name| name.contains("1D"))
        .collect();
    assert_eq!(with_1d, Vec::<&str>::new());
}

#[test]
fn the_common_colormaps_are_in_the_catalog() {
    use crate::utils::colormap::registry;
    let names: Vec<String> = (0..registry::len() as u32)
        .filter_map(|id| registry::with_entry(id, |e| e.name.clone()))
        .collect();
    let missing: Vec<&str> = super::COMMON_COLORMAPS
        .into_iter()
        .filter(|c| !names.iter().any(|n| n == c))
        .collect();
    assert_eq!(missing, Vec::<&str>::new());
}
