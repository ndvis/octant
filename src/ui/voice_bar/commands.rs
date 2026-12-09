//! The voice bar's commands: the utterances it hands the app (spoken, or
//! typed in its field) and the last command's action.

use super::VoiceBar;
use crate::app::AppAction;
use crate::i18n::{PlaybackKey, tr};
use crate::voice::stt::SttEvent;

/// A command's answer for the speaker and the conversation panel. What is
/// spoken and written is the same `text`; the shorter version stops at
/// `short_len`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    /// Full answer text, one sentence per line.
    pub text: String,
    /// Byte length of the shorter prefix spoken when Read all attributes is
    /// off; equals `text.len()` when nothing is trimmed.
    pub short_len: usize,
    /// Read as soon as it comes (a description or summary), unless the
    /// speaker's Speak answers is off.
    pub read_now: bool,
}

impl Answer {
    /// The shorter prefix spoken when Read all attributes is off.
    pub fn short_text(&self) -> &str {
        self.text.get(..self.short_len).unwrap_or(&self.text)
    }

    /// The remainder after [`Self::short_text`] (empty when nothing was cut).
    pub fn remaining(&self) -> &str {
        self.text.get(self.short_len..).unwrap_or("").trim_start()
    }
}

/// Width of the typed command field.
pub(super) const FIELD_W: f32 = 200.0;

/// The typed command field, which the `M` shortcut focuses.
pub fn field_id() -> egui::Id {
    egui::Id::unique("voice_command_field")
}

/// Returns `true` when Enter submitted a single-line `TextEdit`, restoring
/// its focus so the user can keep typing.
pub(super) fn submitted_on_enter(response: &egui::Response, ui: &egui::Ui) -> bool {
    let entered = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if entered {
        response.request_focus();
    }
    entered
}

impl VoiceBar {
    /// The utterances said or typed since the last call, each with its
    /// number.
    pub fn take_utterances(&mut self) -> Vec<(u64, String)> {
        std::mem::take(&mut self.utterances)
    }

    /// Voice command `number`, said as `words`, ran `action`: kept as a
    /// command that ran.
    pub fn command_ran(&mut self, number: u64, words: &str, action: AppAction) {
        self.transcript.ran(number, words, action);
    }

    /// The words of the voice commands that ran, oldest first (tests).
    #[cfg(test)]
    pub fn commands_ran(&self) -> Vec<&str> {
        self.transcript
            .commands
            .iter()
            .map(|r| r.words.as_str())
            .collect()
    }

    /// Takes `text` as said (tests).
    #[cfg(test)]
    pub fn hear(&mut self, text: &str) {
        self.transcript.apply(SttEvent::Final(text.to_string()));
        self.push_utterance(text.to_string());
    }

    /// The current utterance shown and the action beside it (tests).
    #[cfg(test)]
    pub fn current_and_action(&self) -> (Option<&str>, &str) {
        (self.transcript.shown().1, &self.transcript.action)
    }

    /// Utterance `utterance` was not understood: `line` replaces its text
    /// while it is the one shown, else is shown as the last action.
    pub fn not_understood(&mut self, line: String, utterance: u64) {
        self.transcript.not_understood(line, utterance);
    }

    /// The last successful command's `answer`, which the speaker reads by
    /// default (`read_now`: at once).
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    pub fn answered(&mut self, answer: Answer) {
        #[cfg(not(target_arch = "wasm32"))]
        self.speech_answered(answer);
    }

    /// What the last command did, in the UI language.
    pub fn set_last_action(&mut self, text: String) {
        self.transcript.action = text;
    }

    /// Opens the bar for typing, the microphone off.
    pub fn open_for_typing(&mut self) {
        self.open = true;
    }

    /// The typed command field: Enter runs its text as an utterance.
    pub(super) fn command_field(&mut self, ui: &mut egui::Ui) {
        let field = egui::TextEdit::singleline(&mut self.typed)
            .id(field_id())
            .hint_text(tr(PlaybackKey::VoiceTypeHint))
            .desired_width(FIELD_W);
        let response = ui.add(field);
        if submitted_on_enter(&response, ui) {
            let text = self.typed.trim();
            if !text.is_empty() {
                let text = text.to_string();
                self.transcript.apply(SttEvent::Final(text.clone()));
                self.push_utterance(text);
            }
            self.typed.clear();
        }
    }
}
