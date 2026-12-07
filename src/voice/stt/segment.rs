//! Cuts 16 kHz audio into utterances: adaptive VAD (`vad.rs`) starts one
//! (with a short pre-roll so the first sound is whole), and a pause tuned by
//! [`EndpointHint`] or the length a model reads at once ends it. While one is
//! under way, it asks for a partial text every [`PARTIAL_EVERY`] samples and
//! a speculative final once quiet reaches [`SPECULATIVE_QUIET`].

use super::vad::{FrameKind, Vad};
use super::{EndpointHint, SAMPLE_RATE};

const SECOND: usize = SAMPLE_RATE as usize;
/// 10 ms frames, each speech or quiet.
const FRAME: usize = SECOND / 100;
const PRE_ROLL: usize = SECOND / 5;
/// Minimum active speech samples before an utterance can finalize (rejects
/// single keyboard clicks while keeping brief words).
const MIN_SPEECH: usize = SECOND * 8 / 100;
/// Silence windows tuned by command completeness.
const END_QUIET_COMPLETE: usize = SECOND * 22 / 100;
const END_QUIET_DEFAULT: usize = SECOND * 4 / 10;
const END_QUIET_INCOMPLETE: usize = SECOND * 11 / 10;
/// Quiet duration that triggers a speculative final on fast models.
const SPECULATIVE_QUIET: usize = SECOND * 22 / 100;
/// Cap trailing silence passed to the model so long pauses don't hallucinate.
const MAX_TRAILING_SILENCE: usize = SECOND * 15 / 100;
const PARTIAL_EVERY: usize = SECOND / 2;
/// Whisper reads at most 30 s at once.
const MAX_UTTERANCE: usize = SECOND * 28;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Wait,
    /// Transcribe [`Segmenter::audio`] for a partial text.
    Partial,
    /// Quiet has lasted long enough to run a speculative final on fast models.
    Speculate,
    /// The utterance ended: transcribe [`Segmenter::take`] for its final text.
    Final,
}

#[derive(Default)]
pub(super) struct Segmenter {
    vad: Vad,
    audio: Vec<f32>,
    /// Active speech samples heard in the current utterance.
    speech_samples: usize,
    /// Quiet samples since the last speech.
    quiet: usize,
    since_partial: usize,
    /// Whether `Step::Speculate` was already emitted for the current pause.
    speculated: bool,
    hint: EndpointHint,
    /// The part of a frame the last call left over.
    partial_frame: usize,
}

impl Segmenter {
    /// Updates the endpointing window from the latest partial transcript
    /// (`Session` drops hints left over from the previous utterance).
    pub(super) fn set_hint(&mut self, hint: EndpointHint) {
        self.hint = hint;
    }

    fn end_quiet(&self) -> usize {
        match self.hint {
            EndpointHint::Complete => END_QUIET_COMPLETE,
            EndpointHint::Unknown => END_QUIET_DEFAULT,
            EndpointHint::Incomplete => END_QUIET_INCOMPLETE,
        }
    }

    /// Adds `samples`; stops at the first sample that ends an utterance, so
    /// the rest (returned as the count consumed) starts the next one.
    pub(super) fn feed(&mut self, samples: &[f32]) -> (Step, usize) {
        let mut step = Step::Wait;
        let mut used = 0;
        while used < samples.len() {
            let take = (FRAME - self.partial_frame).min(samples.len() - used);
            let frame = &samples[used..used + take];
            used += take;
            self.audio.extend_from_slice(frame);
            self.partial_frame = (self.partial_frame + take) % FRAME;
            match self.step_frame(frame) {
                Step::Final => return (Step::Final, used),
                Step::Speculate => step = Step::Speculate,
                Step::Partial if step != Step::Speculate => step = Step::Partial,
                Step::Partial | Step::Wait => {}
            }
        }
        (step, used)
    }

    /// Advances state for one frame (at most [`FRAME`] samples).
    fn step_frame(&mut self, frame: &[f32]) -> Step {
        let take = frame.len();
        match self.vad.classify(frame) {
            FrameKind::Speech => {
                self.speech_samples += take;
                self.quiet = 0;
                self.speculated = false;
            }
            FrameKind::Hangover => self.quiet = 0,
            FrameKind::Quiet => self.quiet += take,
        }
        if self.speech_samples == 0 {
            let excess = self.audio.len().saturating_sub(PRE_ROLL);
            self.audio.drain(..excess);
            return Step::Wait;
        }
        if self.speech_samples < MIN_SPEECH && self.quiet >= END_QUIET_COMPLETE {
            self.reset_utterance();
            return Step::Wait;
        }
        self.since_partial += take;
        if self.quiet >= self.end_quiet() || self.audio.len() >= MAX_UTTERANCE {
            if self.speech_samples >= MIN_SPEECH {
                return Step::Final;
            }
            self.reset_utterance();
            return Step::Wait;
        }
        if self.speech_samples >= MIN_SPEECH && !self.speculated && self.quiet >= SPECULATIVE_QUIET
        {
            self.speculated = true;
            return Step::Speculate;
        }
        if self.since_partial >= PARTIAL_EVERY {
            self.since_partial = 0;
            return Step::Partial;
        }
        Step::Wait
    }

    /// The speaker stopped: a final text if enough speech was heard.
    pub(super) fn finish(&self) -> Step {
        if self.speech_samples >= MIN_SPEECH {
            Step::Final
        } else {
            Step::Wait
        }
    }

    /// Active speech samples heard so far (used to validate speculative results).
    pub(super) fn speech_samples(&self) -> usize {
        self.speech_samples
    }

    fn trimmed_len(&self) -> usize {
        let trim = self.quiet.saturating_sub(MAX_TRAILING_SILENCE);
        self.audio.len().saturating_sub(trim)
    }

    /// Current utterance audio with excess trailing silence trimmed.
    pub(super) fn audio(&self) -> &[f32] {
        &self.audio[..self.trimmed_len()]
    }

    /// The utterance's audio (trailing silence capped), starting the next one
    /// empty while preserving the VAD's learned noise floor.
    pub(super) fn take(&mut self) -> Vec<f32> {
        let keep = self.trimmed_len();
        let mut audio = std::mem::take(&mut self.audio);
        audio.truncate(keep);
        self.reset_utterance();
        audio
    }

    fn reset_utterance(&mut self) {
        self.audio.clear();
        self.speech_samples = 0;
        self.quiet = 0;
        self.since_partial = 0;
        self.speculated = false;
        self.hint = EndpointHint::Unknown;
        self.partial_frame = 0;
        self.vad.reset_utterance();
    }
}

#[cfg(test)]
#[path = "segment_tests.rs"]
mod tests;
