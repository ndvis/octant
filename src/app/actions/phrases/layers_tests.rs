//! Layers, colors and the export asked in every language.

use super::tests::{action, say, vocab};
use super::{Parsed, Verb, parse, table};
use crate::app::actions::AppAction;
use crate::i18n::Language;

#[test]
fn every_language_handles_layers_colors_and_export() {
    let vocab = vocab();
    for &lang in Language::ALL {
        let overlay = table(lang).overlay[0];
        let cases: [(String, Vec<Parsed>); 5] = [
            (
                format!("{} sst {overlay}", say(lang, Verb::Plot)),
                vec![
                    action(AppAction::SelectVariable { path: "sst".into() }),
                    action(AppAction::AddOverlay),
                ],
            ),
            (
                format!("{} sst", say(lang, Verb::Hide)),
                vec![action(AppAction::SetLayerVisible {
                    layer: "sst".into(),
                    visible: false,
                })],
            ),
            (
                format!("{} sst", say(lang, Verb::Remove)),
                vec![action(AppAction::RemoveOverlay {
                    layer: "sst".into(),
                })],
            ),
            (
                format!("{} 250 300", say(lang, Verb::Range)),
                vec![action(AppAction::SetColorRange {
                    min: 250.0,
                    max: 300.0,
                    layer: None,
                })],
            ),
            (
                format!("{} pdf", say(lang, Verb::Export)),
                vec![action(AppAction::Export {
                    format: Some("pdf".into()),
                })],
            ),
        ];
        for (said, expected) in cases {
            assert_eq!(parse(&said, &vocab, lang), expected, "{lang:?} '{said}'");
        }
    }
}

#[test]
fn a_pause_written_as_a_comma_keeps_the_overlay() {
    let vocab = vocab();
    let en = |said: &str| parse(said, &vocab, Language::English);
    assert_eq!(en("Plot SST, as an overlay."), en("plot sst as an overlay"));
    assert_eq!(
        en("plot sst, as an overlay"),
        [
            action(AppAction::SelectVariable { path: "sst".into() }),
            action(AppAction::AddOverlay),
        ]
    );
}

#[test]
fn a_command_naming_two_variables_is_not_understood() {
    let vocab = vocab();
    let en = |said: &str| parse(said, &vocab, Language::English);
    // One variable is staged at a time: neither name is dropped unsaid.
    assert_eq!(
        en("select sst t2m"),
        [Parsed::NotUnderstood("select sst t2m".into())]
    );
    assert_eq!(
        en("Select SST. T2M."),
        [Parsed::NotUnderstood("select sst t2m".into())]
    );
    assert_eq!(
        en("plot sst sst"),
        en("plot sst"),
        "said twice, one variable"
    );
    assert_eq!(
        en("select sst, then select t2m"),
        [
            action(AppAction::SelectVariable { path: "sst".into() }),
            action(AppAction::SelectVariable { path: "t2m".into() }),
        ]
    );
}

#[test]
fn a_pause_written_in_cjk_punctuation_keeps_the_command_whole() {
    let vocab = vocab();
    let zh = |said: &str| parse(said, &vocab, Language::ChineseSimp);
    assert_eq!(zh("绘制 sst，叠加"), zh("绘制 sst 叠加"));
    assert_eq!(zh("绘制 sst、叠加"), zh("绘制 sst 叠加"));
    assert_eq!(
        zh("转到。2020"),
        parse("go to 2020", &vocab, Language::English)
    );
    assert_eq!(
        zh("绘制 sst，叠加"),
        [
            action(AppAction::SelectVariable { path: "sst".into() }),
            action(AppAction::AddOverlay),
        ]
    );
}
