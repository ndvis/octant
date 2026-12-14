//! Pluggable speech-to-text interface for desktop and WebAssembly.
//!
//! Octant ships without a built-in STT engine. Downstream applications can
//! register an [`SttProvider`] at startup via [`register_provider`] before
//! calling [`crate::run`]; when registered, the voice bar enables its
//! microphone toggle, frequency pulsar, and model selector on both desktop
//! and WebAssembly.
//!
//! The [`SpeechToText`] trait is streaming-first (`push` / `finish` / `poll` /
//! `set_prompt`) so both windowed models (Whisper) and true streaming models
//! with semantic end-of-turn detection (Moonshine, Kyutai STT, Parakeet, or
//! cloud WebSocket services) plug in behind the same interface.

use std::sync::OnceLock;

/// Samples per second every STT provider receives (mono `f32`).
pub const SAMPLE_RATE: u32 = 16_000;

/// Metadata for a selectable STT model offered by an [`SttProvider`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SttModelInfo {
    /// Provider-specific model identifier passed to [`SttProvider::open`]
    /// (e.g. `"tiny"`, `"moonshine-base"`, `"kyutai-stt-1b"`).
    pub id: &'static str,
    /// Human-readable name shown in the voice bar's model selector.
    pub name: &'static str,
    /// Approximate download size in megabytes (`0` for remote/cloud models).
    pub megabytes: u64,
}

/// Events emitted by an active [`SpeechToText`] session.
#[derive(Clone, Debug, PartialEq)]
pub enum SttEvent {
    /// The words so far of the utterance being spoken; replaces the last.
    Partial(String),
    /// An utterance's final text.
    Final(String),
    /// Getting ready: downloading the model (the share done, `0.0..=1.0`) or,
    /// `None`, loading it.
    Preparing(Option<f32>),
    /// Ready to transcribe.
    Ready,
    /// Transcription failed; the message says why.
    Failed(String),
}

/// Context given to a provider before it listens (language + vocabulary prompt).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hints {
    /// The language spoken, as an ISO 639-1 code (the UI language).
    pub language: String,
    /// Vocabulary/context prompt (command phrasings, dataset variable names).
    pub prompt: String,
}

/// Active streaming speech-to-text session.
///
/// Intentionally does not require `Send` so WebAssembly providers backed by
/// browser-main-thread handles (`web_sys::Worker`, `Rc<RefCell<...>>`) can
/// implement it directly.
pub trait SpeechToText {
    /// Adds [`SAMPLE_RATE`] mono `f32` samples.
    fn push(&mut self, samples: &[f32]);

    /// Signals that the user stopped speaking so any in-flight utterance ends
    /// with a [`SttEvent::Final`].
    fn finish(&mut self);

    /// Returns the next event without blocking.
    fn poll(&mut self) -> Option<SttEvent>;

    /// Replaces the prompt [`Hints`] gave, without reloading the model.
    fn set_prompt(&mut self, prompt: &str);
}

/// Factory for listing selectable models and opening [`SpeechToText`] sessions.
pub trait SttProvider: Send + Sync {
    /// Static catalog of selectable models offered on the current platform
    /// (the first entry is used as the default).
    fn models(&self) -> &'static [SttModelInfo];

    /// Opens a session for `model_id` with language and prompt `hints`.
    fn open(&self, model_id: &str, hints: Hints) -> Option<Box<dyn SpeechToText>>;
}

static PROVIDER: OnceLock<Box<dyn SttProvider>> = OnceLock::new();

/// Registers the global STT provider. Call once at startup before launching
/// Octant; subsequent calls are ignored.
pub fn register_provider(provider: impl SttProvider + 'static) {
    PROVIDER.set(Box::new(provider)).ok();
}

/// Returns `true` when an STT provider has been registered.
pub fn is_available() -> bool {
    PROVIDER.get().is_some()
}

/// Returns the registered provider's model catalog, or an empty slice if none
/// is registered.
pub fn models() -> &'static [SttModelInfo] {
    PROVIDER.get().map_or(&[], |p| p.models())
}

/// Opens a session for `model_id` from the registered provider, or returns
/// `None` if no provider is registered or the provider cannot open the model.
pub fn open(model_id: &str, hints: Hints) -> Option<Box<dyn SpeechToText>> {
    PROVIDER.get().and_then(|p| p.open(model_id, hints))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    struct MockStt {
        pushed: Rc<RefCell<usize>>,
        finished: Rc<RefCell<bool>>,
        prompts: Rc<RefCell<Vec<String>>>,
        events: VecDeque<SttEvent>,
    }

    impl SpeechToText for MockStt {
        fn push(&mut self, samples: &[f32]) {
            *self.pushed.borrow_mut() += samples.len();
        }

        fn finish(&mut self) {
            *self.finished.borrow_mut() = true;
        }

        fn poll(&mut self) -> Option<SttEvent> {
            self.events.pop_front()
        }

        fn set_prompt(&mut self, prompt: &str) {
            self.prompts.borrow_mut().push(prompt.to_string());
        }
    }

    #[test]
    fn mock_stt_works_without_send() {
        let pushed = Rc::new(RefCell::new(0));
        let finished = Rc::new(RefCell::new(false));
        let prompts = Rc::new(RefCell::new(Vec::new()));
        let mut stt: Box<dyn SpeechToText> = Box::new(MockStt {
            pushed: Rc::clone(&pushed),
            finished: Rc::clone(&finished),
            prompts: Rc::clone(&prompts),
            events: VecDeque::from([SttEvent::Ready, SttEvent::Final("play".into())]),
        });
        stt.push(&[0.1, 0.2, 0.3]);
        stt.set_prompt("plot sst");
        stt.finish();
        assert_eq!(*pushed.borrow(), 3);
        assert!(*finished.borrow());
        assert_eq!(*prompts.borrow(), vec!["plot sst".to_string()]);
        assert_eq!(stt.poll(), Some(SttEvent::Ready));
        assert_eq!(stt.poll(), Some(SttEvent::Final("play".into())));
        assert_eq!(stt.poll(), None);
    }
}
