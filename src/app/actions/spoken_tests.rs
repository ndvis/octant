//! Answers worded for the speaker.

use super::{answer, number};
use crate::app::actions::Done;
use crate::app::actions::ask::DimSummary;
use crate::app::actions::outcome::VariableCard;
use crate::plots::PlotType;
use crate::ui::voice_bar::Answer;

fn attrs(n: usize) -> Vec<(String, String)> {
    (1..=n)
        .map(|i| (format!("key_{i}"), format!("v{i}")))
        .collect()
}

fn variable(attributes: Vec<(String, String)>) -> Done {
    Done::VariableShown {
        name: "t2m".into(),
        long_name: Some("2 metre temperature".into()),
        units: Some("K".into()),
        dims: vec![
            DimSummary {
                name: "time".into(),
                size: 3,
                first: "2020-01-01".into(),
                last: "2020-01-03".into(),
            },
            DimSummary {
                name: "level".into(),
                size: 1,
                first: "500".into(),
                last: "500".into(),
            },
        ],
        card: VariableCard {
            lines: Vec::new(),
            attributes,
        },
    }
}

#[test]
fn numbers_are_read_with_four_significant_digits() {
    let read: Vec<String> = [0.0, 273.15, 0.000_125, 101_325.0, -3.5, 1.0]
        .into_iter()
        .map(number)
        .collect();
    assert_eq!(read, ["0", "273.1", "0.000125", "101325", "-3.5", "1"]);
}

#[test]
fn a_variable_reads_its_first_attributes_then_points_to_the_panel() {
    let spoken = answer(&variable(attrs(5)));
    assert_eq!(
        spoken.spoken,
        "t2m, 2 metre temperature, K. time, 3 values, from 2020-01-01 to 2020-01-03. \
         level: 500. key 1: v1. key 2: v2. key 3: v3. \
         See more in the conversation panel."
    );
    assert!(spoken.read_now);
    assert_eq!(
        spoken.shown,
        "t2m - 2 metre temperature [K]\ntime (3): 2020-01-01 - 2020-01-03\nlevel: 500\n\
         key_1: v1\nkey_2: v2\nkey_3: v3\nkey_4: v4\nkey_5: v5"
    );
}

#[test]
fn every_attribute_is_read_when_asked_up_to_twelve() {
    let all = answer(&variable(attrs(5))).spoken_all;
    assert!(all.ends_with("key 4: v4. key 5: v5."), "{all}");
    let capped = answer(&variable(attrs(14))).spoken_all;
    assert!(
        capped.ends_with("key 12: v12. See more in the conversation panel."),
        "{capped}"
    );
    let few = answer(&variable(attrs(3))).spoken;
    assert!(few.ends_with("key 3: v3."), "{few}");
}

#[test]
fn a_summary_reads_the_plot_its_slice_and_values() {
    let done = Done::ViewShown {
        variable: "t2m".into(),
        plot_type: PlotType::Heatmap,
        step: Some(("time".into(), "2020-01-02".into())),
        colormap: "viridis".into(),
        overlays: 1,
        staged: None,
        units: Some("K".into()),
        values: Some((210.123, 315.0)),
        slice: vec![("level".into(), "500".into())],
        card: VariableCard::default(),
    };
    let spoken = answer(&done);
    assert_eq!(
        spoken.spoken,
        format!(
            "t2m as {}. time: 2020-01-02. level: 500. Values from 210.1 to 315 K. \
             Colormap viridis. Overlays: 1.",
            PlotType::Heatmap.display_name()
        )
    );
    assert!(spoken.read_now);
}

#[test]
fn other_answers_are_read_as_their_line_and_not_at_once() {
    let spoken = answer(&Done::Colormap("viridis".into()));
    assert_eq!(
        spoken,
        Answer {
            shown: "Colormap viridis".into(),
            spoken: "Colormap viridis".into(),
            spoken_all: "Colormap viridis".into(),
            read_now: false,
        }
    );
}

#[test]
fn details_start_with_the_card_then_every_attribute_but_only_people_s_are_read() {
    let mut done = variable(vec![
        ("_FillValue".into(), "nan".into()),
        ("comment".into(), "c".into()),
    ]);
    if let Done::VariableShown { card, .. } = &mut done {
        card.lines = vec!["[float32]".into(), "Shape: [3]".into()];
    }
    let spoken = answer(&done);
    assert_eq!(
        spoken.shown,
        "t2m - 2 metre temperature [K]\n[float32]\nShape: [3]\n\
         time (3): 2020-01-01 - 2020-01-03\nlevel: 500\n_FillValue: nan\ncomment: c"
    );
    assert!(
        spoken.spoken.ends_with("level: 500. comment: c."),
        "{}",
        spoken.spoken
    );
}

#[test]
fn a_summary_reads_the_attributes_only_when_all_are_asked_for() {
    let done = Done::ViewShown {
        variable: "t2m".into(),
        plot_type: PlotType::Heatmap,
        step: None,
        colormap: "viridis".into(),
        overlays: 0,
        staged: None,
        units: None,
        values: None,
        slice: Vec::new(),
        card: VariableCard {
            lines: vec!["[float32]".into()],
            attributes: attrs(2),
        },
    };
    let spoken = answer(&done);
    let line = format!(
        "t2m as {}. Colormap viridis.",
        PlotType::Heatmap.display_name()
    );
    assert_eq!(
        spoken.spoken,
        format!("{line} See more in the conversation panel.")
    );
    assert_eq!(spoken.spoken_all, format!("{line} key 1: v1. key 2: v2."));
}
