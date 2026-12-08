//! The conversation panel (the desktop only): opened by the voice bar's
//! conversation button, it shows what the speaker reads and its choices: the
//! source (the last answer, the command input or the typed text), the text
//! read, the last answer in full (every attribute) folded under Details when
//! the source is the answer, Speak answers (descriptions and summaries read
//! as they come), Read all attributes (the answer read with every attribute,
//! at once) and, on a row of its own, the Speak button (Stop while busy).

use super::VoiceBar;
use super::speech::Source;
use crate::i18n::{CommonKey, PlaybackKey, tr};
use crate::ui::icons::{Icon, IconSize, ToolbarButton, UiIconExt};
use crate::ui::toolbar::roving::{BarNav, Stop};

/// The panel's width.
const PANEL_W: f32 = 360.0;
/// Height past which the text read scrolls.
const TEXT_MAX_H: f32 = 220.0;

impl VoiceBar {
    /// The conversation button, `enabled` while the speaker can speak the UI
    /// language; a click toggles the panel.
    pub(super) fn conversation_button(
        &mut self,
        ui: &mut egui::Ui,
        nav: &mut BarNav,
        enabled: bool,
    ) {
        let hover = tr(PlaybackKey::VoiceConversationHover);
        let button = ToolbarButton::new(Icon::Conversation, hover).compact(true);
        let button = ui
            .add_enabled(enabled, button)
            .on_disabled_hover_text(tr(PlaybackKey::VoiceSpeakHover));
        nav.push(&button, Stop::Button);
        egui::Popup::from_toggle_button_response(&button)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(PANEL_W)
            .show(|ui| self.conversation_panel(ui));
    }

    pub(super) fn conversation_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tr(PlaybackKey::VoiceConversation)).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.close_button(tr(CommonKey::CloseEsc)).clicked() {
                    ui.close();
                }
            });
        });
        let s = &mut self.speech;
        ui.horizontal_wrapped(|ui| {
            let sources = [
                (Source::Answer, PlaybackKey::VoiceSourceAnswer),
                (Source::Input, PlaybackKey::VoiceSourceInput),
                (Source::Typed, PlaybackKey::VoiceSourceTyped),
            ];
            for (source, key) in sources {
                ui.radio_value(&mut s.source, source, tr(key));
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("voice_conversation_text")
            .max_height(TEXT_MAX_H)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let text = s.text().trim();
                if text.is_empty() {
                    ui.weak(tr(PlaybackKey::VoiceNothingToSpeak));
                } else {
                    ui.label(text);
                }
                let shown = s.answer.shown.trim();
                if s.source == Source::Answer && !shown.is_empty() {
                    details(ui, &mut s.details_open, shown);
                }
            });
        ui.separator();
        ui.checkbox(&mut s.speak_answers, tr(PlaybackKey::VoiceSpeakAnswers));
        ui.checkbox(
            &mut s.read_all_attributes,
            tr(PlaybackKey::VoiceReadAllAttributes),
        );
        let (icon, label) = s.speak_button();
        if ui.icon_button(icon, label).clicked() {
            s.speak_or_stop();
        }
    }
}

/// The last answer in full (`shown`: every attribute) under a Details row
/// that folds it: a right chevron while closed, a down one while `open`.
fn details(ui: &mut egui::Ui, open: &mut bool, shown: &str) {
    let chevron = if *open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let label = tr(PlaybackKey::VoiceAnswerDetails);
    let row = ui.horizontal(|ui| {
        let toggle = ToolbarButton::new(chevron, label)
            .compact(true)
            .icon_size(IconSize::Xs);
        let clicked = ui.add(toggle).clicked();
        let text = egui::Label::new(egui::RichText::new(label).weak()).sense(egui::Sense::click());
        clicked || ui.add(text).clicked()
    });
    if row.inner {
        *open = !*open;
    }
    if *open {
        ui.label(egui::RichText::new(shown).small().weak());
    }
}
