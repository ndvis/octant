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
        card: VariableCard { attributes },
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
fn a_variable_short_text_stops_after_first_attributes_and_remainder_follows() {
    let ans = answer(&variable(attrs(5)));
    assert_eq!(
        ans.short_text(),
        "2 metre temperature, kelvin.\n\
         time, 3 values, from 2020-01-01 to 2020-01-03.\n\
         level: 500.\n\
         key 1: v1.\n\
         key 2: v2.\n\
         key 3: v3."
    );
    assert_eq!(ans.remaining(), "key 4: v4.\nkey 5: v5.");
    assert_eq!(
        ans.text,
        format!("{}\n{}", ans.short_text(), ans.remaining())
    );
    assert!(ans.read_now);
}

#[test]
fn every_attribute_is_included_in_full_text_without_cap() {
    let all = answer(&variable(attrs(17)));
    assert!(all.text.ends_with("key 17: v17."), "{}", all.text);
    assert!(all.short_text().ends_with("key 3: v3."));
    assert!(all.remaining().starts_with("key 4: v4."));
    assert!(all.remaining().ends_with("key 17: v17."));
    let few = answer(&variable(attrs(3)));
    assert!(few.short_text().ends_with("key 3: v3."));
    assert_eq!(few.remaining(), "");
    assert_eq!(few.short_len, few.text.len());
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
    let ans = answer(&done);
    assert_eq!(
        ans.short_text(),
        format!(
            "t2m as {}.\ntime: 2020-01-02.\nlevel: 500.\nValues from 210.1 to 315 kelvin.\n\
             Colormap viridis.\nOverlays: 1.",
            PlotType::Heatmap.display_name()
        )
    );
    assert_eq!(ans.remaining(), "");
    assert!(ans.read_now);
}

#[test]
fn other_answers_are_read_as_their_line_and_not_at_once() {
    let ans = answer(&Done::Colormap("viridis".into()));
    assert_eq!(
        ans,
        Answer {
            text: "Colormap viridis".into(),
            short_len: "Colormap viridis".len(),
            read_now: false,
        }
    );
}

#[test]
fn internal_attributes_are_excluded_from_spoken_and_written_text() {
    let done = variable(vec![
        ("_FillValue".into(), "nan".into()),
        ("comment".into(), "c".into()),
    ]);
    let ans = answer(&done);
    assert!(
        ans.text.ends_with("level: 500.\ncomment: c."),
        "{}",
        ans.text
    );
    assert!(!ans.text.contains("FillValue"));
    assert_eq!(ans.remaining(), "");
}

#[test]
fn a_summary_puts_attributes_in_the_remainder_until_read_all() {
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
            attributes: attrs(2),
        },
    };
    let ans = answer(&done);
    let line = format!(
        "t2m as {}.\nColormap viridis.",
        PlotType::Heatmap.display_name()
    );
    assert_eq!(ans.short_text(), line);
    assert_eq!(ans.remaining(), "key 1: v1.\nkey 2: v2.");
    assert_eq!(ans.text, format!("{line}\nkey 1: v1.\nkey 2: v2."));
}

#[test]
fn spoken_text_keeps_full_description_and_uses_long_name_or_name() {
    let long_description = "Daily averaged sea surface temperature measured from orbital radiometers across global ocean basins, reprocessed for climate consistency";
    let done = Done::VariableShown {
        name: "sea_surface_temperature".into(),
        long_name: Some("Sea Surface Temperature".into()),
        units: Some("degree_C".into()),
        dims: vec![DimSummary {
            name: "valid_time".into(),
            size: 1,
            first: "2020-01-01".into(),
            last: "2020-01-01".into(),
        }],
        card: VariableCard {
            attributes: vec![
                ("empty_attr".into(), "   ".into()),
                ("description".into(), long_description.into()),
                ("classes".into(), "1: forest, 2: water".into()),
            ],
        },
    };
    let ans = answer(&done);
    assert_eq!(
        ans.text,
        format!(
            "Sea Surface Temperature, degrees Celsius.\n\
             valid time: 2020-01-01.\n\
             description: {long_description}.\n\
             classes: 1: forest. 2: water."
        )
    );
    assert_eq!(ans.remaining(), "");

    let unnamed = Done::VariableShown {
        name: "sea_surface_temperature".into(),
        long_name: None,
        units: Some("m s-1".into()),
        dims: Vec::new(),
        card: VariableCard::default(),
    };
    assert_eq!(
        answer(&unnamed).text,
        "sea surface temperature, meters per second."
    );
}
