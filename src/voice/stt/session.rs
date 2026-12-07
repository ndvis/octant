//! A [`WindowModel`] given audio and stops one input at a time, the
//! utterances cut by the [`Segmenter`]: each utterance that ends is
//! transcribed for its final text at once; a partial text is only marked
//! due, and transcribed by [`Session::partial`] once the inputs waiting have
//! been taken, so a slow model skips stale partials instead of falling
//! behind; and only while the last transcription took at most
//! [`LIVE_BUDGET`], so a model too slow for live text (one browser CPU
//! thread) spends its time on final texts. Run by [`super::Windowed`] on the desktop and by the browser's
//! voice worker.

use super::segment::{Segmenter, Step};
use super::{EndpointHint, SttEvent, WindowModel};
use web_time::{Duration, Instant};

/// The longest a transcription may take for partial texts to keep coming.
pub const LIVE_BUDGET: Duration = Duration::from_secs(1);

pub enum Input {
    Audio(Vec<f32>),
    /// Endpointing hint derived from the latest partial transcript.
    Hint(EndpointHint),
    /// The speaker stopped.
    Finish,
}

pub struct Session<M> {
    model: M,
    seg: Segmenter,
    partial_due: bool,
    speculate_due: bool,
    /// Cached speculative text `(speech_samples, text)` valid if no more
    /// speech arrives before `Step::Final`. Only `Ok` results are cached so
    /// transient errors are never emitted twice.
    speculative: Option<(usize, String)>,
    /// A partial text of the utterance under way was given, so hints (read
    /// from partial texts) are about it; a hint arriving before that is from
    /// the previous utterance's text and is dropped.
    hints_open: bool,
    /// The last transcription was quick enough for partial texts.
    live: bool,
    budget: Duration,
}

impl<M: WindowModel> Session<M> {
    pub fn new(model: M) -> Self {
        Self {
            model,
            seg: Segmenter::default(),
            partial_due: false,
            speculate_due: false,
            speculative: None,
            hints_open: false,
            live: true,
            budget: LIVE_BUDGET,
        }
    }

    /// A session that starts with final texts only, giving partial texts
    /// once a transcription shows the model is quick: for a model that is
    /// likely slow (the browser's), whose first partial would hold back the
    /// first final text.
    pub fn finals_first(model: M) -> Self {
        Self {
            live: false,
            ..Self::new(model)
        }
    }

    /// Takes `input`, giving `emit` the final text of every utterance it
    /// ends.
    pub fn take(&mut self, input: Input, emit: &mut impl FnMut(SttEvent)) {
        match input {
            Input::Audio(samples) => {
                let mut rest = samples.as_slice();
                while !rest.is_empty() {
                    let (step, used) = self.seg.feed(rest);
                    rest = &rest[used..];
                    match step {
                        Step::Final => self.finish_utterance(emit),
                        Step::Speculate => self.speculate_due = true,
                        Step::Partial => self.partial_due = true,
                        Step::Wait => {}
                    }
                }
            }
            Input::Hint(hint) if self.hints_open => self.seg.set_hint(hint),
            Input::Hint(_) => {}
            Input::Finish if self.seg.finish() == Step::Final => self.finish_utterance(emit),
            Input::Finish => {}
        }
    }

    /// Transcribes the utterance under way for a partial or speculative final
    /// text, if one is due.
    pub fn partial(&mut self, emit: &mut impl FnMut(SttEvent)) {
        let speculate = std::mem::take(&mut self.speculate_due);
        let partial = std::mem::take(&mut self.partial_due);
        if !self.live || (!speculate && !partial) {
            return;
        }
        let speech = self.seg.speech_samples();
        self.hints_open = true;
        let result = timed(
            &mut self.model,
            self.seg.audio(),
            self.budget,
            &mut self.live,
        );
        if speculate && let Ok(text) = &result {
            self.speculative = Some((speech, text.clone()));
        }
        send(result, SttEvent::Partial, emit);
    }

    fn finish_utterance(&mut self, emit: &mut impl FnMut(SttEvent)) {
        self.partial_due = false;
        self.speculate_due = false;
        self.hints_open = false;
        let speech = self.seg.speech_samples();
        let audio = self.seg.take();
        let result = match self.speculative.take() {
            Some((cached_speech, text)) if cached_speech == speech => Ok(text),
            _ => timed(&mut self.model, &audio, self.budget, &mut self.live),
        };
        send(result, SttEvent::Final, emit);
    }
}

/// `model`'s text for `audio`, setting `live` to whether it came within
/// `budget`.
fn timed(
    model: &mut impl WindowModel,
    audio: &[f32],
    budget: Duration,
    live: &mut bool,
) -> Result<String, String> {
    let started = Instant::now();
    let result = model.transcribe(audio);
    *live = started.elapsed() <= budget;
    result
}

/// `result` as `kind`, a failure as `Failed`; empty text is not sent.
fn send(
    result: Result<String, String>,
    kind: fn(String) -> SttEvent,
    emit: &mut impl FnMut(SttEvent),
) {
    match result {
        Ok(text) if text.trim().is_empty() => {}
        Ok(text) => emit(kind(text.trim().to_string())),
        Err(e) => emit(SttEvent::Failed(e)),
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
