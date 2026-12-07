use super::*;
use crate::voice::stt::SAMPLE_RATE;

/// Says "slow" or "quick" after taking that long.
struct Model {
    delay: Duration,
}

impl WindowModel for Model {
    fn transcribe(&mut self, _: &[f32]) -> Result<String, String> {
        std::thread::sleep(self.delay);
        Ok(if self.delay > Duration::ZERO {
            "slow"
        } else {
            "quick"
        }
        .into())
    }
}

/// The events of half a second of speech, then a partial.
fn half_second(session: &mut Session<Model>) -> Vec<SttEvent> {
    let mut events = Vec::new();
    let mut emit = |e| events.push(e);
    session.take(Input::Audio(vec![0.3; SAMPLE_RATE as usize / 2]), &mut emit);
    session.partial(&mut emit);
    events
}

#[test]
fn a_slow_model_gives_final_texts_only() {
    let mut session = Session::new(Model {
        delay: Duration::from_millis(30),
    });
    session.budget = Duration::from_millis(10);
    assert_eq!(
        half_second(&mut session),
        [SttEvent::Partial("slow".into())]
    );
    assert!(
        half_second(&mut session).is_empty(),
        "too slow for partials"
    );
    let mut events = Vec::new();
    session.take(Input::Finish, &mut |e| events.push(e));
    assert_eq!(events, [SttEvent::Final("slow".into())]);
}

#[test]
fn finals_first_waits_for_a_quick_transcription() {
    let mut session = Session::finals_first(Model {
        delay: Duration::ZERO,
    });
    assert!(half_second(&mut session).is_empty());
    session.take(Input::Finish, &mut |_| {});
    assert_eq!(
        half_second(&mut session),
        [SttEvent::Partial("quick".into())]
    );
}

#[test]
fn a_quick_transcription_brings_partials_back() {
    let mut session = Session::new(Model {
        delay: Duration::from_millis(30),
    });
    session.budget = Duration::from_millis(10);
    half_second(&mut session);
    session.model.delay = Duration::ZERO;
    session.take(Input::Finish, &mut |_| {});
    assert_eq!(
        half_second(&mut session),
        [SttEvent::Partial("quick".into())]
    );
}

#[test]
fn speculative_final_reuses_cached_transcription_when_quiet_continues() {
    struct Counting(usize);
    impl WindowModel for Counting {
        fn transcribe(&mut self, _: &[f32]) -> Result<String, String> {
            self.0 += 1;
            Ok(format!("call {}", self.0))
        }
    }
    let mut session = Session::new(Counting(0));
    let mut events = Vec::new();
    let mut emit = |e| events.push(e);
    // 300 ms speech, then 310 ms quiet (80 ms hangover + 230 ms quiet -> Speculate).
    session.take(
        Input::Audio(vec![0.3; SAMPLE_RATE as usize * 3 / 10]),
        &mut emit,
    );
    session.take(
        Input::Audio(vec![0.0; SAMPLE_RATE as usize * 31 / 100]),
        &mut emit,
    );
    session.partial(&mut emit);
    assert_eq!(session.model.0, 1);
    // Another 200 ms quiet hits Final without re-running the model.
    session.take(
        Input::Audio(vec![0.0; SAMPLE_RATE as usize * 2 / 10]),
        &mut emit,
    );
    assert_eq!(session.model.0, 1);
    assert_eq!(
        events,
        [
            SttEvent::Partial("call 1".into()),
            SttEvent::Final("call 1".into()),
        ]
    );
}

#[test]
fn speculative_error_is_not_cached_or_re_emitted_as_duplicate() {
    struct Flaky(usize);
    impl WindowModel for Flaky {
        fn transcribe(&mut self, _: &[f32]) -> Result<String, String> {
            self.0 += 1;
            if self.0 == 1 {
                Err("transient".into())
            } else {
                Ok("recovered".into())
            }
        }
    }
    let mut session = Session::new(Flaky(0));
    let mut events = Vec::new();
    let mut emit = |e| events.push(e);
    session.take(
        Input::Audio(vec![0.3; SAMPLE_RATE as usize * 3 / 10]),
        &mut emit,
    );
    session.take(
        Input::Audio(vec![0.0; SAMPLE_RATE as usize * 31 / 100]),
        &mut emit,
    );
    session.partial(&mut emit);
    session.take(
        Input::Audio(vec![0.0; SAMPLE_RATE as usize * 2 / 10]),
        &mut emit,
    );
    assert_eq!(
        events,
        [
            SttEvent::Failed("transient".into()),
            SttEvent::Final("recovered".into()),
        ]
    );
}

#[test]
fn a_hint_from_the_previous_utterance_does_not_shorten_the_next() {
    let mut session = Session::new(Model {
        delay: Duration::ZERO,
    });
    let mut events = Vec::new();
    let mut emit = |e| events.push(e);
    let ms = |n: usize| SAMPLE_RATE as usize * n / 1000;
    session.take(Input::Audio(vec![0.3; ms(300)]), &mut emit);
    session.take(Input::Audio(vec![0.0; ms(500)]), &mut emit);
    // The app answers utterance A's text after A has ended and B begun.
    session.take(Input::Audio(vec![0.3; ms(300)]), &mut emit);
    session.take(Input::Hint(EndpointHint::Complete), &mut emit);
    // 350 ms of quiet ends B only under the stale Complete hint (300 ms).
    session.take(Input::Audio(vec![0.0; ms(350)]), &mut emit);
    assert_eq!(events, [SttEvent::Final("quick".into())]);
}
