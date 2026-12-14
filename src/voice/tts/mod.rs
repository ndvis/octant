//! Pluggable text-to-speech interface for desktop and WebAssembly.
//!
//! Octant ships without a built-in TTS engine. Downstream applications can
//! register a [`TtsProvider`] at startup via [`register_provider`] before
//! calling [`crate::run`]; when registered, the voice bar enables its Speak
//! controls, voice selector, and conversation panel on both desktop and
//! WebAssembly.

use std::sync::OnceLock;

/// Metadata for a selectable voice offered by a [`TtsProvider`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceInfo {
    /// Short voice name (e.g. `"alex"`).
    pub name: &'static str,
    /// Human-readable label shown in the voice dropdown (e.g. `"Alex (US)"`).
    pub label: &'static str,
    /// Provider-specific voice identifier passed to [`TtsBackend::say`].
    pub id: &'static str,
}

/// Active text-to-speech speaker session.
///
/// Intentionally does not require `Send` so WebAssembly providers backed by
/// browser-main-thread handles (`web_sys::Worker`, `AudioContext`, `Rc`) can
/// implement it directly.
pub trait TtsBackend {
    /// Queues `text` to be spoken with an optional provider voice identifier
    /// (`None` selects the provider's default voice).
    fn say(&self, text: &str, voice_id: Option<&str>);

    /// Stops any speech currently playing or queued.
    fn stop(&self);

    /// Returns `true` while the backend is downloading weights or warming up.
    fn is_preparing(&self) -> bool;

    /// Returns `true` while audio is actively playing (used to mute the mic).
    fn is_speaking(&self) -> bool;

    /// Returns `true` if the speaker permanently exited (e.g. fatal error),
    /// signalling the UI to drop and lazily recreate it on the next request.
    fn has_ended(&self) -> bool;
}

/// Factory for creating [`TtsBackend`] sessions and listing available voices.
pub trait TtsProvider: Send + Sync {
    /// Static catalog of selectable voices exposed in the voice bar dropdown.
    fn voices(&self) -> &'static [VoiceInfo];

    /// Starts a new speaker session.
    fn start(&self) -> Box<dyn TtsBackend>;
}

static PROVIDER: OnceLock<Box<dyn TtsProvider>> = OnceLock::new();

/// Registers the global TTS provider. Call once at startup before launching
/// Octant; subsequent calls are ignored.
pub fn register_provider(provider: impl TtsProvider + 'static) {
    PROVIDER.set(Box::new(provider)).ok();
}

/// Returns `true` when a TTS provider has been registered.
pub fn is_available() -> bool {
    PROVIDER.get().is_some()
}

/// Returns the registered provider's voice catalog, or an empty slice if none
/// is registered.
pub fn voices() -> &'static [VoiceInfo] {
    PROVIDER.get().map_or(&[], |p| p.voices())
}

/// Starts a speaker from the registered provider, or returns `None` if no
/// provider is registered.
pub fn start_speaker() -> Option<Box<dyn TtsBackend>> {
    PROVIDER.get().map(|p| p.start())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    type SpokenLog = Rc<RefCell<Vec<(String, Option<String>)>>>;

    struct MockSpeaker {
        spoken: SpokenLog,
        stopped: Rc<RefCell<bool>>,
    }

    impl TtsBackend for MockSpeaker {
        fn say(&self, text: &str, voice_id: Option<&str>) {
            self.spoken
                .borrow_mut()
                .push((text.to_string(), voice_id.map(str::to_string)));
        }

        fn stop(&self) {
            *self.stopped.borrow_mut() = true;
        }

        fn is_preparing(&self) -> bool {
            false
        }

        fn is_speaking(&self) -> bool {
            false
        }

        fn has_ended(&self) -> bool {
            false
        }
    }

    #[test]
    fn mock_backend_records_calls_without_send() {
        let spoken = Rc::new(RefCell::new(Vec::new()));
        let stopped = Rc::new(RefCell::new(false));
        let speaker: Box<dyn TtsBackend> = Box::new(MockSpeaker {
            spoken: Rc::clone(&spoken),
            stopped: Rc::clone(&stopped),
        });
        speaker.say("hello", Some("alex"));
        speaker.stop();
        assert_eq!(
            *spoken.borrow(),
            vec![("hello".to_string(), Some("alex".to_string()))]
        );
        assert!(*stopped.borrow());
        assert!(!speaker.is_preparing());
        assert!(!speaker.is_speaking());
        assert!(!speaker.has_ended());
    }
}
