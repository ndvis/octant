//! The voice bar's STT provider: the model selector (when a provider is
//! registered) and opening a session for the current UI language.

use super::VoiceBar;
use crate::i18n::{PlaybackKey, tr};
use crate::voice::stt::{self, SpeechToText, SttModelInfo};

impl VoiceBar {
    /// The selected STT model, falling back to the provider's default (first).
    fn selected_model(&self) -> Option<&'static SttModelInfo> {
        self.model.or_else(|| stt::models().first())
    }

    /// Opens the provider for the UI language, told its commands' phrasings.
    pub(super) fn open_provider(&mut self) -> Option<Box<dyn SpeechToText>> {
        let model = self.selected_model()?;
        self.language = crate::i18n::language();
        let hints = stt::Hints {
            language: self.language.code().to_string(),
            prompt: crate::app::voice_prompt(self.language, &self.prompt_more),
        };
        stt::open(model.id, hints)
    }

    /// Prompts `more` from the next utterance on: after a failure, every
    /// verb or the names closest to one not found, so a retry is heard
    /// right; nothing more once a command ran.
    pub(crate) fn prompt_more(&mut self, more: crate::app::PromptMore) {
        if self.prompt_more == more {
            return;
        }
        self.prompt_more = more;
        if let Some(stt) = &mut self.stt {
            stt.set_prompt(&crate::app::voice_prompt(self.language, &self.prompt_more));
        }
    }

    /// Replaces the provider; what the old one was getting ready is forgotten.
    pub(super) fn set_provider(&mut self, stt: Option<Box<dyn SpeechToText>>) {
        self.stt = stt;
        self.owes_final = false;
        self.transcript.provider_dropped();
    }

    /// Whether the UI language is not the provider's.
    pub(super) fn language_changed(&self) -> bool {
        self.language != crate::i18n::language()
    }

    /// Opens the provider again in a new UI language while listening, once
    /// it gave the final text it owed from when the microphone stopped (a
    /// language changed meanwhile would lose it).
    pub(super) fn follow_language(&mut self) {
        if self.is_listening() && self.language_changed() && !self.owes_final {
            self.reopen();
        }
    }

    /// Replaces the provider by a new one while listening (the model or the
    /// UI language changed), else drops it.
    pub(super) fn reopen(&mut self) {
        let stt = if self.is_listening() {
            self.open_provider()
        } else {
            None
        };
        self.set_provider(stt);
        self.transcript.clear();
    }
}

/// The STT model select; a new choice takes over while listening.
pub(super) fn model_menu(voice: &mut VoiceBar, ui: &mut egui::Ui) -> Option<egui::Response> {
    let models = stt::models();
    let current = voice.selected_model()?;
    let mut chosen = current;
    let response = egui::ComboBox::from_id_salt("voice_model")
        .selected_text(current.name)
        .show_ui(ui, |ui| {
            for model in models {
                let mut buf = [0u8; 64];
                let label = if model.megabytes > 0 {
                    crate::i18n::fill(
                        &mut buf,
                        tr(PlaybackKey::VoiceModelSize),
                        &[&model.name, &model.megabytes],
                    )
                } else {
                    model.name
                };
                ui.selectable_value(&mut chosen, model, label);
            }
        })
        .response
        .on_hover_text(tr(PlaybackKey::VoiceModelHover));
    if chosen != current {
        voice.model = Some(chosen);
        voice.reopen();
    }
    Some(response)
}
