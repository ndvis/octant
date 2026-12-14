//! Text to speech in the voice bar (`voice::tts`, active when a provider is
//! registered). The speaker reads one of three sources (`Source`): the last
//! successful command's answer (the default), the command input (the last
//! utterance said or typed) or the text typed in its own field. The Speak
//! button reads the source, and while the speaker is busy turns into Stop;
//! Enter in the field reads its text (typing picks that source);
//! descriptions and summaries are read as they come unless Speak answers is
//! off. The conversation panel (`conversation.rs`) shows what is read. The
//! speaker starts with the first text and is dropped when the bar closes.
//! While it speaks the microphone's audio is dropped, so the speech to text
//! never hears it.

use super::VoiceBar;
use super::commands::{Answer, submitted_on_enter};
use crate::i18n::{Language, PlaybackKey, language, tr};
use crate::ui::icons::{Icon, ToolbarButton};
use crate::ui::toolbar::roving::{BarNav, Stop};
use crate::voice::tts::{self, TtsBackend, VoiceInfo};

/// What the speaker reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Source {
    /// The last successful command's answer.
    #[default]
    Answer,
    /// The last utterance said or typed as a command.
    Input,
    /// The text to speak field's text.
    Typed,
}

/// The speaker, what it reads and its choices. Session only.
pub(super) struct Speech {
    /// Started by the first text, dropped when the bar closes.
    pub(super) speaker: Option<Box<dyn TtsBackend>>,
    /// The text to speak field's text.
    pub(super) typed: String,
    /// The voice it is spoken in: `None`, the model's own.
    pub(super) voice: Option<&'static VoiceInfo>,
    pub(super) source: Source,
    pub(super) answer: Answer,
    /// The last utterance said or typed as a command.
    pub(super) input: String,
    /// Answers marked `read_now` are read as they come.
    pub(super) speak_answers: bool,
    /// Answers are read with every attribute, not the first few.
    pub(super) read_all_attributes: bool,
}

impl Default for Speech {
    fn default() -> Self {
        Self {
            speaker: None,
            typed: String::new(),
            voice: None,
            source: Source::default(),
            answer: Answer::default(),
            input: String::new(),
            speak_answers: true,
            read_all_attributes: false,
        }
    }
}

impl Speech {
    /// The text the source will speak.
    pub(super) fn text(&self) -> &str {
        match self.source {
            Source::Answer if self.read_all_attributes => &self.answer.text,
            Source::Answer => self.answer.short_text(),
            Source::Input => &self.input,
            Source::Typed => &self.typed,
        }
    }

    /// Remainder of the answer that will not be spoken (empty when all is
    /// spoken or for non-answer sources).
    pub(super) fn muted_text(&self) -> &str {
        match self.source {
            Source::Answer if !self.read_all_attributes => self.answer.remaining(),
            _ => "",
        }
    }

    /// Speaking, or getting ready to: the Speak button stops instead.
    pub(super) fn is_busy(&self) -> bool {
        (self.speaker.as_deref()).is_some_and(|s| s.is_speaking() || s.is_preparing())
    }

    /// The Speak button's icon and hover: Stop while busy.
    pub(super) fn speak_button(&self) -> (Icon, &'static str) {
        if self.is_busy() {
            (Icon::Stop, tr(PlaybackKey::VoiceStopSpeaking))
        } else {
            (Icon::Speaker, tr(PlaybackKey::VoiceSpeakHover))
        }
    }

    /// Stops the speech while busy, else reads the source's text.
    pub(super) fn speak_or_stop(&mut self) {
        match &self.speaker {
            Some(speaker) if self.is_busy() => speaker.stop(),
            _ => self.speak_source(),
        }
    }

    /// Reads the source's text.
    pub(super) fn speak_source(&mut self) {
        let text = match self.source {
            Source::Answer if self.read_all_attributes => self.answer.text.as_str(),
            Source::Answer => self.answer.short_text(),
            Source::Input => self.input.as_str(),
            Source::Typed => self.typed.as_str(),
        };
        say(&mut self.speaker, text, self.voice);
    }
}

/// Reads `text` (nothing when blank), starting the speaker the first time.
fn say(speaker: &mut Option<Box<dyn TtsBackend>>, text: &str, voice: Option<&'static VoiceInfo>) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    if speaker.is_none() {
        *speaker = tts::start_speaker();
    }
    if let Some(s) = speaker.as_deref() {
        s.say(text, voice.map(|v| v.id));
    }
}

/// Whether the speaker can speak the UI language.
pub(super) fn speaks_ui_language() -> bool {
    language() == Language::English
}

impl VoiceBar {
    /// The speaker is talking: the microphone's audio is not transcribed.
    pub(super) fn is_speaking(&self) -> bool {
        self.speech
            .speaker
            .as_deref()
            .is_some_and(TtsBackend::is_speaking)
    }

    /// Keeps `answer` as the last one, reading it at once when it asks to be
    /// and Speak answers is on.
    pub(super) fn speech_answered(&mut self, answer: Answer) {
        let s = &mut self.speech;
        s.answer = answer;
        if tts::is_available() && s.answer.read_now && s.speak_answers && speaks_ui_language() {
            let text = if s.read_all_attributes {
                s.answer.text.as_str()
            } else {
                s.answer.short_text()
            };
            say(&mut s.speaker, text, s.voice);
        }
    }

    /// The Speak button, the conversation button, the text field and the
    /// voice select, laid out right to left, registering the buttons and
    /// voice select with `nav`.
    pub(super) fn speech_controls(&mut self, ui: &mut egui::Ui, nav: &mut BarNav) {
        if self
            .speech
            .speaker
            .as_deref()
            .is_some_and(TtsBackend::has_ended)
        {
            self.speech.speaker = None;
        }
        let english = speaks_ui_language();
        let hover = tr(PlaybackKey::VoiceSpeakHover);
        let (icon, label) = self.speech.speak_button();
        let button = ToolbarButton::new(icon, label).compact(true);
        let button = ui
            .add_enabled(english, button)
            .on_disabled_hover_text(hover);
        nav.push(&button, Stop::Button);
        self.conversation_button(ui, nav, english);
        let busy = self.speech.speaker.as_deref();
        if busy.is_some_and(TtsBackend::is_preparing) {
            ui.spinner();
        }
        if busy.is_some_and(|s| s.is_preparing() || s.is_speaking()) {
            ui.ctx().request_repaint_after(super::POLL_EVERY);
        }
        let field = egui::TextEdit::singleline(&mut self.speech.typed)
            .id_salt("voice_speak_field")
            .hint_text(tr(PlaybackKey::VoiceSpeakHint))
            .desired_width(super::commands::FIELD_W);
        let field = ui.add_enabled(english, field).on_disabled_hover_text(hover);
        if field.changed() {
            self.speech.source = Source::Typed;
        }
        if submitted_on_enter(&field, ui) {
            self.speech.source = Source::Typed;
            self.speech.speak_source();
        } else if button.clicked() {
            self.speech.speak_or_stop();
        }
        let voice = ui.add_enabled_ui(english, |ui| self.voice_menu(ui)).inner;
        nav.push(&voice, Stop::Button);
    }

    /// The voice select: the model's own, then the catalog's.
    fn voice_menu(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let default = tr(PlaybackKey::VoiceDefault);
        let current = self.speech.voice.map_or(default, |v| v.label);
        egui::ComboBox::from_id_salt("voice_tts_voice")
            .selected_text(current)
            .height(320.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.speech.voice, None, default);
                for voice in tts::voices() {
                    let choice: Option<&'static VoiceInfo> = Some(voice);
                    ui.selectable_value(&mut self.speech.voice, choice, voice.label);
                }
            })
            .response
            .on_hover_text(tr(PlaybackKey::VoiceVoiceHover))
    }
}
