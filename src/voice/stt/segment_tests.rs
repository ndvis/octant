use super::*;

const SPEECH: [f32; FRAME] = [0.3; FRAME];
const QUIET: [f32; FRAME] = [0.0; FRAME];

/// Feeds `frames` 10 ms frames of `frame`; the steps that were not Wait.
fn run(seg: &mut Segmenter, frame: &[f32], frames: usize) -> Vec<Step> {
    (0..frames)
        .map(|_| seg.feed(frame).0)
        .filter(|&s| s != Step::Wait)
        .collect()
}

#[test]
fn silence_asks_nothing_and_keeps_only_the_pre_roll() {
    let mut seg = Segmenter::default();
    assert!(run(&mut seg, &QUIET, 500).is_empty());
    assert_eq!(seg.audio.len(), PRE_ROLL, "kept for the first sound");
    assert_eq!(seg.finish(), Step::Wait);
}

#[test]
fn brief_click_is_dropped_without_finalizing() {
    let mut seg = Segmenter::default();
    run(&mut seg, &QUIET, 50);
    // 20 ms click (< MIN_SPEECH) followed by silence never finalizes.
    assert!(run(&mut seg, &SPEECH, 2).is_empty());
    assert!(run(&mut seg, &QUIET, 50).is_empty());
    assert_eq!(seg.finish(), Step::Wait);
}

#[test]
fn speech_then_a_pause_gives_partials_speculate_and_final() {
    let mut seg = Segmenter::default();
    run(&mut seg, &QUIET, 100);
    // One second of speech: a partial every half second.
    assert_eq!(run(&mut seg, &SPEECH, 100), [Step::Partial, Step::Partial]);
    // Hangover (80 ms) + default quiet (400 ms) = 48 frames.
    let steps = run(&mut seg, &QUIET, 48);
    assert!(steps.contains(&Step::Speculate));
    assert_eq!(steps.last(), Some(&Step::Final));
    let audio = seg.take();
    // Trailing silence is capped to MAX_TRAILING_SILENCE.
    assert_eq!(
        audio.len(),
        PRE_ROLL + SECOND + (8 * FRAME) + MAX_TRAILING_SILENCE
    );
    assert_eq!(seg.finish(), Step::Wait, "the next utterance starts empty");
}

#[test]
fn endpoint_hints_tighten_and_extend_the_silence_window() {
    let mut fast = Segmenter::default();
    run(&mut fast, &QUIET, 10);
    run(&mut fast, &SPEECH, 30);
    // Without a hint during speech, 30 quiet frames is not enough (needs 48).
    assert!(!run(&mut fast, &QUIET, 20).contains(&Step::Final));
    fast.set_hint(EndpointHint::Complete);
    assert_eq!(run(&mut fast, &QUIET, 10).last(), Some(&Step::Final));

    let mut patient = Segmenter::default();
    run(&mut patient, &QUIET, 10);
    run(&mut patient, &SPEECH, 30);
    patient.set_hint(EndpointHint::Incomplete);
    // Still waiting after 600 ms of quiet.
    assert!(!run(&mut patient, &QUIET, 60).contains(&Step::Final));
    // Finalizes once 1100 ms + hangover is reached.
    assert_eq!(run(&mut patient, &QUIET, 60).last(), Some(&Step::Final));
}

#[test]
fn a_long_utterance_ends_at_the_model_length() {
    let mut seg = Segmenter::default();
    let steps = run(&mut seg, &SPEECH, MAX_UTTERANCE / FRAME);
    assert_eq!(steps.last(), Some(&Step::Final));
}

#[test]
fn the_rest_of_a_chunk_after_a_final_is_left_over() {
    let mut seg = Segmenter::default();
    seg.feed(&[0.0; PRE_ROLL]);
    seg.feed(&[0.3; SECOND]);
    let quiet = vec![0.0; END_QUIET_DEFAULT + 8 * FRAME + 1_000];
    let (step, used) = seg.feed(&quiet);
    assert_eq!((step, used), (Step::Final, END_QUIET_DEFAULT + 8 * FRAME));
}

#[test]
fn finishing_mid_speech_gives_a_final() {
    let mut seg = Segmenter::default();
    run(&mut seg, &QUIET, 10);
    run(&mut seg, &SPEECH, 10);
    assert_eq!(seg.finish(), Step::Final);
}
