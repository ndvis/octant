//! The voice bar: drawn in the playback bar's place while open (the top
//! bar's Voice button), with the microphone toggle, a disk pulsing with its
//! frequencies and the live transcript (or the listening state) from the
//! chosen speech to text provider (`voice::stt`), and a field to type
//! commands in. It reads nothing from the app: each final utterance, said
//! or typed, is handed out (`take_utterances`) for the app to run as
//! commands (`app::actions`), and what the last one did is shown beside the
//! transcript (`set_last_action`). On the desktop the speaker reads the last
//! answer, the command input or text typed for it (`speech.rs`), shown in the
//! conversation panel (`conversation.rs`).

mod bar;
mod commands;
#[cfg(not(target_arch = "wasm32"))]
mod conversation;
mod listening;
mod model_menu;
mod pulsar;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod sheet;
#[cfg(not(target_arch = "wasm32"))]
mod speech;
#[cfg(test)]
mod tests;
mod transcript;

use crate::i18n::{Language, PlaybackKey, tr};
use crate::ui::toast::{Severity, report};
use crate::voice::Capture;
use crate::voice::resample::Resampler;
use crate::voice::spectrum::Spectrum;
use crate::voice::stt::{self, Provider, SpeechToText};
pub use bar::show_voice_bar;
pub use commands::{Answer, field_id};
use listening::Listening;
use pulsar::Pulsar;
use transcript::Transcript;

/// Seconds the provider is still polled after the microphone stops (or the
/// model it waited for gets ready), for the last final text.
// shortcut: a fixed wait; a provider saying it has nothing left would end it
// sooner, worth it if the idle repaints show up.
const FINAL_WAIT: f64 = 30.0;
/// How often the provider is polled while nothing else repaints.
const POLL_EVERY: std::time::Duration = std::time::Duration::from_millis(100);

/// Whether the bar is open and, while it listens, the microphone. Session
/// only: the microphone never opens by itself on launch.
#[derive(Default)]
pub struct VoiceBar {
    open: bool,
    listening: Option<Listening>,
    pulsar: Pulsar,
    /// Kept after the microphone stops, until the bar closes, so the last
    /// utterance's final text still arrives.
    stt: Option<Box<dyn SpeechToText>>,
    provider: Provider,
    /// The UI language the provider was opened in.
    language: Language,
    /// What the prompt adds after a failure, until a command runs.
    prompt_more: crate::app::PromptMore,
    transcript: Transcript,
    /// Until when (egui time) the provider is polled for a last final text.
    final_until: f64,
    /// The microphone stopped and the provider's last final text has not
    /// come yet: a new UI language waits for it before replacing it.
    owes_final: bool,
    /// Utterances (said or typed) not yet run as commands, each with its
    /// number (`Transcript::finals`).
    utterances: Vec<(u64, String)>,
    /// The typed command field's text.
    typed: String,
    /// Text to speech: the speaker, what it reads and its choices.
    #[cfg(not(target_arch = "wasm32"))]
    speech: speech::Speech,
}

impl VoiceBar {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn is_listening(&self) -> bool {
        self.listening.is_some()
    }

    /// Opens the bar listening, or closes it and releases the microphone.
    pub fn toggle(&mut self) {
        if self.open {
            self.open = false;
            self.release();
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.speech.speaker = None;
            }
        } else {
            self.open = true;
            self.listen();
        }
    }

    /// Stops the microphone at `now`; the utterance under way still ends
    /// with its final text.
    pub(super) fn stop(&mut self, now: f64) {
        if self.listening.take().is_some()
            && let Some(stt) = &mut self.stt
        {
            stt.finish();
            self.final_until = now + FINAL_WAIT;
            self.owes_final = true;
        }
        self.pulsar.reset();
    }

    /// Stops the microphone and drops the provider.
    fn release(&mut self) {
        self.listening = None;
        self.set_provider(None);
        self.pulsar.reset();
    }

    pub(super) fn listen(&mut self) {
        match Capture::start() {
            Ok(capture) => {
                self.listening = Some(Listening::new(capture));
                if self.stt.is_none() {
                    let stt = self.open_provider();
                    self.set_provider(stt);
                }
                self.transcript.clear();
            }
            Err(e) => report(Severity::Error, tr(PlaybackKey::VoiceMicError), e),
        }
    }

    /// Feeds the samples recorded since the last frame to the disk and the
    /// provider, and takes the provider's text.
    pub(super) fn update(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        self.follow_language();
        if let Some(l) = &self.listening
            && l.capture.failed()
        {
            if l.capture.sample_rate() > 0 {
                // A microphone that stopped after it opened.
                self.stop(now);
            } else {
                // Refused (the web's prompt): no model downloads for audio
                // that never comes.
                self.release();
            }
        }
        self.poll(ctx, now);
        let muted = self.muted();
        let Some(l) = &mut self.listening else {
            return;
        };
        l.samples.clear();
        l.capture.drain(&mut l.samples);
        if muted {
            l.samples.clear();
        }
        let rate = l.capture.sample_rate();
        l.check_silence(rate);
        if l.spectrum.is_none() && rate > 0 {
            l.spectrum = Some(Spectrum::new(rate));
        }
        if let Some(spectrum) = &mut l.spectrum {
            spectrum.push(&l.samples, |column| self.pulsar.push(column));
        }
        if let Some(stt) = &mut self.stt
            && rate > 0
        {
            let resampler = l.resampler.get_or_insert_with(|| Resampler::new(rate));
            l.resampled.clear();
            resampler.push(&l.samples, &mut l.resampled);
            stt.push(&l.resampled);
        }
        ctx.request_repaint();
    }

    /// Hands `text`, a final utterance said or typed, to the app; it is the
    /// speaker's command input too.
    fn push_utterance(&mut self, text: String) {
        #[cfg(not(target_arch = "wasm32"))]
        self.speech.input.clone_from(&text);
        self.utterances.push((self.transcript.finals(), text));
    }

    /// The speaker is talking: what the microphone hears is dropped, so
    /// neither the disk nor the speech to text takes it.
    pub(super) fn muted(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        let muted = self.is_speaking();
        #[cfg(target_arch = "wasm32")]
        let muted = false;
        muted
    }

    /// Takes the provider's events, polling again soon while it gets ready
    /// or a final text may still come.
    fn poll(&mut self, ctx: &egui::Context, now: f64) {
        let Some(stt) = &mut self.stt else {
            return;
        };
        let was_preparing = self.transcript.is_preparing();
        let mut gave_up = false;
        while let Some(event) = stt.poll() {
            let text = match &event {
                stt::SttEvent::Final(text) => Some(text.clone()),
                _ => None,
            };
            gave_up |= self.transcript.apply(event);
            if let Some(text) = text {
                // `push_utterance`'s, while the provider is borrowed.
                #[cfg(not(target_arch = "wasm32"))]
                self.speech.input.clone_from(&text);
                self.utterances.push((self.transcript.finals(), text));
                self.owes_final = false;
            }
        }
        self.owes_final &= now < self.final_until;
        if gave_up {
            self.set_provider(None);
            return;
        }
        if was_preparing && !self.transcript.is_preparing() {
            // The audio held while it loaded is transcribed now.
            self.final_until = now + FINAL_WAIT;
        }
        if self.transcript.is_preparing() || now < self.final_until {
            ctx.request_repaint_after(POLL_EVERY);
        }
    }
}
