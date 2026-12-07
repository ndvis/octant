//! Text to speech in the voice bar (`voice::tts`, the desktop only): a field
//! of text to speak, apart from the command field, with a Speak button and a
//! voice select. Enter or the button speaks the text, starting the speaker
//! the first time; it is dropped when the bar closes. Phonon 31m speaks
//! English only, so they are off in other languages. While it speaks the
//! microphone's audio is dropped, so the speech to text never hears it.

use super::VoiceBar;
use super::commands::submitted_on_enter;
use crate::i18n::{Language, PlaybackKey, language, tr};
use crate::ui::icons::{Icon, ToolbarButton};
use crate::ui::toolbar::roving::{BarNav, Stop};
use crate::voice::tts::Speaker;
use crate::voice::tts::voices::{VOICES, Voice};

impl VoiceBar {
    /// The speaker is talking: the microphone's audio is not transcribed.
    pub(super) fn is_speaking(&self) -> bool {
        self.speaker.as_ref().is_some_and(Speaker::is_speaking)
    }

    /// The Speak button, the text field and the voice select, laid out right
    /// to left, registering the button and voice select with `nav`.
    pub(super) fn speech_controls(&mut self, ui: &mut egui::Ui, nav: &mut BarNav) {
        if self.speaker.as_ref().is_some_and(Speaker::has_ended) {
            self.speaker = None;
        }
        let english = language() == Language::English;
        let hover = tr(PlaybackKey::VoiceSpeakHover);
        let button = ToolbarButton::new(Icon::Speaker, hover).compact(true);
        let button = ui
            .add_enabled(english, button)
            .on_disabled_hover_text(hover);
        nav.push(&button, Stop::Button);
        let busy = self.speaker.as_ref();
        if busy.is_some_and(Speaker::is_preparing) {
            ui.spinner();
        }
        if busy.is_some_and(|s| s.is_preparing() || s.is_speaking()) {
            ui.ctx().request_repaint_after(super::POLL_EVERY);
        }
        let field = egui::TextEdit::singleline(&mut self.to_speak)
            .id_salt("voice_speak_field")
            .hint_text(tr(PlaybackKey::VoiceSpeakHint))
            .desired_width(super::commands::FIELD_W);
        let field = ui.add_enabled(english, field).on_disabled_hover_text(hover);
        if submitted_on_enter(&field, ui) || button.clicked() {
            self.speak_text();
        }
        let voice = ui.add_enabled_ui(english, |ui| self.voice_menu(ui)).inner;
        nav.push(&voice, Stop::Button);
    }

    /// Speaks the field's text, which it then clears.
    fn speak_text(&mut self) {
        let text = self.to_speak.trim();
        if !text.is_empty() {
            let speaker = self.speaker.get_or_insert_with(Speaker::start);
            speaker.say(text, self.tts_voice);
        }
        self.to_speak.clear();
    }

    /// The voice select: the model's own, then the catalog's.
    fn voice_menu(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let default = tr(PlaybackKey::VoiceDefault);
        let current = self.tts_voice.map_or(default, |v| v.label);
        egui::ComboBox::from_id_salt("voice_tts_voice")
            .selected_text(current)
            .height(320.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.tts_voice, None, default);
                for voice in VOICES {
                    let choice: Option<&'static Voice> = Some(voice);
                    ui.selectable_value(&mut self.tts_voice, choice, voice.label);
                }
            })
            .response
            .on_hover_text(tr(PlaybackKey::VoiceVoiceHover))
    }
}
