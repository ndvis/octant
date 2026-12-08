use super::*;

fn play() -> AppAction {
    AppAction::Play
}

#[test]
fn the_previous_command_shown_is_the_last_that_ran() {
    let mut t = Transcript::default();
    assert_eq!(t.shown(), (None, None));
    t.apply(SttEvent::Partial("plot".into()));
    assert_eq!(t.shown(), (None, Some("plot")));
    t.apply(SttEvent::Final("plot sst".into()));
    assert_eq!(t.shown(), (None, Some("plot sst")));
    t.ran(1, "plot sst", play());
    t.apply(SttEvent::Partial("bananas".into()));
    assert_eq!(t.shown(), (Some("plot sst"), Some("bananas")));
    // Not understood: the message takes its place, and as nothing ran the
    // next one still follows plot sst.
    t.apply(SttEvent::Final("bananas".into()));
    t.action = "Plotted sst".into();
    t.not_understood("Command not understood: bananas".into(), t.finals());
    assert_eq!(
        t.shown(),
        (Some("plot sst"), Some("Command not understood: bananas"))
    );
    assert_eq!(t.action, "");
    t.apply(SttEvent::Final("play".into()));
    assert_eq!(t.shown(), (Some("plot sst"), Some("play")));
}

#[test]
fn a_command_running_several_actions_is_kept_once() {
    let mut t = Transcript::default();
    t.ran(
        1,
        "plot sst",
        AppAction::SelectVariable { path: "sst".into() },
    );
    t.ran(1, "plot sst", AppAction::Plot { plot_type: None });
    t.ran(2, "play", play());
    assert_eq!(
        t.commands,
        [
            Ran {
                number: 1,
                words: "plot sst".into(),
                actions: vec![
                    AppAction::SelectVariable { path: "sst".into() },
                    AppAction::Plot { plot_type: None }
                ],
            },
            Ran {
                number: 2,
                words: "play".into(),
                actions: vec![play()],
            },
        ]
    );
}

#[test]
fn the_line_jumps_only_when_an_utterance_begins() {
    let mut t = Transcript::default();
    t.apply(SttEvent::Partial("play".into()));
    let jumps = t.jumps;
    t.apply(SttEvent::Partial("play it".into()));
    t.apply(SttEvent::Final("play it".into()));
    assert_eq!(t.jumps, jumps, "the partial became final in place");
    t.apply(SttEvent::Final("next step".into()));
    assert_eq!(t.jumps, jumps + 1, "a typed command begins one");
}

#[test]
fn only_the_newest_commands_that_ran_are_kept() {
    let mut t = Transcript::default();
    for i in 0..KEEP_COMMANDS as u64 + 5 {
        t.ran(i, &format!("step {i}"), play());
    }
    let words: Vec<&str> = t.commands.iter().map(|r| r.words.as_str()).collect();
    assert_eq!(words.len(), KEEP_COMMANDS);
    assert_eq!((words[0], words[KEEP_COMMANDS - 1]), ("step 5", "step 24"));
}

#[test]
fn a_late_not_understood_never_replaces_a_newer_utterance() {
    let mut t = Transcript::default();
    t.apply(SttEvent::Final("open era5, bananas".into()));
    let bananas = t.finals();
    t.apply(SttEvent::Final("play".into()));
    t.not_understood("Command not understood: bananas".into(), bananas);
    assert_eq!(t.shown(), (None, Some("play")));
    assert_eq!(t.action, "Command not understood: bananas");
}
