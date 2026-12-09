use super::*;

#[test]
fn closed_until_toggled_and_closing_releases_the_microphone() {
    let mut voice = VoiceBar::default();
    assert!(!voice.is_open() && !voice.is_listening());
    // Opens even without a microphone (CI): the failure is a toast.
    voice.toggle();
    assert!(voice.is_open());
    voice.toggle();
    assert!(!voice.is_open() && !voice.is_listening());
}

/// A provider that replays `events`.
struct Replay(std::collections::VecDeque<crate::voice::stt::SttEvent>);

impl SpeechToText for Replay {
    fn push(&mut self, _: &[f32]) {}
    fn finish(&mut self) {}
    fn poll(&mut self) -> Option<crate::voice::stt::SttEvent> {
        self.0.pop_front()
    }
    fn set_prompt(&mut self, _: &str) {}
}

/// A provider that keeps the prompts it is given.
struct Prompts(std::rc::Rc<std::cell::RefCell<Vec<String>>>);

impl SpeechToText for Prompts {
    fn push(&mut self, _: &[f32]) {}
    fn finish(&mut self) {}
    fn poll(&mut self) -> Option<crate::voice::stt::SttEvent> {
        None
    }
    fn set_prompt(&mut self, prompt: &str) {
        self.0.borrow_mut().push(prompt.to_string());
    }
}

#[test]
fn more_is_prompted_once_until_a_command_runs() {
    use crate::app::{PromptMore, voice_prompt};
    let given = std::rc::Rc::default();
    let mut voice = VoiceBar {
        stt: Some(Box::new(Prompts(std::rc::Rc::clone(&given)))),
        ..VoiceBar::default()
    };
    let offered = PromptMore {
        every_verb: false,
        names: vec!["sst".into(), "ssta".into()],
    };
    voice.prompt_more(offered.clone());
    voice.prompt_more(offered.clone());
    voice.prompt_more(PromptMore::default());
    let plain = voice_prompt(Language::English, &PromptMore::default());
    assert_eq!(
        *given.borrow(),
        [voice_prompt(Language::English, &offered), plain]
    );
}

#[test]
fn a_provider_that_fails_to_get_ready_is_dropped() {
    use crate::voice::stt::SttEvent::{Failed, Preparing, Ready};
    let ctx = egui::Context::default();
    // Failing while downloading: dropped, so listening again starts afresh.
    let mut voice = VoiceBar {
        stt: Some(Box::new(Replay(
            [Preparing(Some(0.4)), Failed("offline".into())].into(),
        ))),
        ..VoiceBar::default()
    };
    voice.update(&ctx);
    assert!(voice.stt.is_none());
    // Failing once ready (one transcription): kept, it still runs.
    voice.stt = Some(Box::new(Replay(
        [Preparing(None), Ready, Failed("once".into())].into(),
    )));
    voice.update(&ctx);
    assert!(voice.stt.is_some());
}

#[test]
fn listening_again_keeps_the_loading_state_and_dropping_forgets_it() {
    use crate::voice::stt::SttEvent::{Failed, Preparing};
    let ctx = egui::Context::default();
    let mut voice = VoiceBar {
        stt: Some(Box::new(Replay([Preparing(None)].into()))),
        ..VoiceBar::default()
    };
    voice.update(&ctx);
    // Listening again clears the text only: still loading, and a failure
    // while loading still drops the provider.
    voice.transcript.clear();
    assert!(voice.transcript.is_preparing());
    voice.stt = Some(Box::new(Replay([Failed("no memory".into())].into())));
    voice.update(&ctx);
    assert!(voice.stt.is_none());
    // A provider dropped while it got ready (the microphone refused) leaves
    // no download showing.
    voice.stt = Some(Box::new(Replay([Preparing(Some(0.03))].into())));
    voice.update(&ctx);
    assert!(voice.transcript.is_preparing());
    voice.release();
    assert!(!voice.transcript.is_preparing());
}

#[test]
fn a_new_ui_language_keeps_a_stopped_provider_for_its_last_text() {
    let ctx = egui::Context::default();
    let mut voice = VoiceBar {
        stt: Some(Box::new(Replay(Default::default()))),
        language: Language::Spanish,
        ..VoiceBar::default()
    };
    voice.update(&ctx);
    assert!(
        voice.stt.is_some(),
        "not listening: kept until listening again"
    );
    assert!(voice.language_changed());
}

#[test]
fn the_final_text_owed_after_stopping_ends_the_wait() {
    use crate::voice::stt::SttEvent::Final;
    let ctx = egui::Context::default();
    let mut voice = VoiceBar {
        stt: Some(Box::new(Replay([Final("play".into())].into()))),
        owes_final: true,
        final_until: f64::INFINITY,
        ..VoiceBar::default()
    };
    voice.update(&ctx);
    assert!(!voice.owes_final, "the last final text came");
    voice.owes_final = true;
    voice.final_until = 0.0;
    voice.update(&ctx);
    assert!(!voice.owes_final, "the wait for it ended");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_speaker_keeps_the_last_answer_and_command_input() {
    let mut voice = VoiceBar::default();
    voice.hear("describe sst");
    // Not read now: no speaker is started.
    let answer = Answer {
        text: "sst.\ncomment: c.".into(),
        short_len: "sst.".len(),
        read_now: false,
    };
    voice.answered(answer.clone());
    assert_eq!(voice.speech.answer, answer);
    assert_eq!(voice.speech.input, "describe sst");
    assert_eq!(voice.speech.text(), "sst.");
    assert_eq!(voice.speech.muted_text(), "comment: c.");
    assert!(voice.speech.speaker.is_none());
    // Read all attributes reads everything and leaves no muted text.
    voice.speech.read_all_attributes = true;
    assert_eq!(voice.speech.text(), "sst.\ncomment: c.");
    assert_eq!(voice.speech.muted_text(), "");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_source_picks_the_text_read() {
    let mut speech = speech::Speech {
        answer: Answer {
            text: "sst.\nall.".into(),
            short_len: "sst.".len(),
            read_now: true,
        },
        input: "describe sst".into(),
        typed: "hello".into(),
        ..speech::Speech::default()
    };
    assert_eq!(speech.source, speech::Source::Answer);
    assert_eq!(speech.text(), "sst.");
    assert_eq!(speech.muted_text(), "all.");
    speech.source = speech::Source::Input;
    assert_eq!(speech.text(), "describe sst");
    assert_eq!(speech.muted_text(), "");
    speech.source = speech::Source::Typed;
    assert_eq!(speech.text(), "hello");
    assert_eq!(speech.muted_text(), "");
    assert!(speech.speak_answers && !speech.read_all_attributes);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn speak_turns_into_stop_only_while_busy() {
    let speech = speech::Speech::default();
    // No speaker yet: nothing to stop.
    assert!(!speech.is_busy());
    assert_eq!(speech.speak_button().0, crate::ui::icons::Icon::Speaker);
}
