//! The conversation panel (the desktop only): opened by the voice bar's
//! conversation button, it shows what the speaker reads and its choices: the
//! source (the last answer, the command input or the typed text), the text
//! to be spoken in strong color followed by any unspoken remainder in muted
//! color (when Read all attributes is on, all text is spoken and strong),
//! Speak answers (descriptions and summaries read as they come), Read all
//! attributes and, on a row of its own, the Speak button (Stop while busy).

use super::VoiceBar;
use super::speech::Source;
use crate::i18n::{CommonKey, PlaybackKey, tr};
use crate::ui::icons::{Icon, ToolbarButton, UiIconExt};
use crate::ui::toolbar::roving::{BarNav, Stop};

/// The panel's inner width.
pub(super) const PANEL_W: f32 = 360.0;
/// Height past which the text read scrolls.
const TEXT_MAX_H: f32 = 240.0;
/// Balanced padding around all four edges of the panel.
const PANEL_MARGIN: egui::Margin = egui::Margin::symmetric(14, 12);
/// Padding inside the scroll area; the right side leaves room for the
/// floating scrollbar.
const TEXT_MARGIN: egui::Margin = egui::Margin {
    left: 0,
    right: 12,
    top: 4,
    bottom: 4,
};

/// Popup frame for the conversation panel with padding on all sides.
pub(super) fn panel_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::popup(style).inner_margin(PANEL_MARGIN)
}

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
            .frame(panel_frame(ui.style()))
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
        ui.add_space(4.0);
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
        ui.add_space(4.0);
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("voice_conversation_text")
            .max_height(TEXT_MAX_H)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Frame::NONE.inner_margin(TEXT_MARGIN).show(ui, |ui| {
                    let spoken = s.text().trim();
                    let muted = s.muted_text().trim();
                    let structured = s.source == Source::Answer;
                    if spoken.is_empty() && muted.is_empty() {
                        ui.weak(tr(PlaybackKey::VoiceNothingToSpeak));
                    } else {
                        if !spoken.is_empty() {
                            show_lines(ui, spoken, true, structured);
                        }
                        if !muted.is_empty() {
                            show_lines(ui, muted, false, structured);
                        }
                    }
                });
            });
        ui.separator();
        ui.add_space(4.0);
        ui.checkbox(&mut s.speak_answers, tr(PlaybackKey::VoiceSpeakAnswers));
        ui.checkbox(
            &mut s.read_all_attributes,
            tr(PlaybackKey::VoiceReadAllAttributes),
        );
        ui.add_space(6.0);
        let (icon, label) = s.speak_button();
        if ui.icon_button(icon, label).clicked() {
            s.speak_or_stop();
        }
    }
}

/// Renders each non-empty line of `text` at the normal body font size.
/// When `structured` is true (answers), `key: value` lines use the same
/// stacked layout as the Dimensions panel's Attributes popup (key on top,
/// value below, 4 px gap): strong key + normal value while `active`
/// (spoken), weak key + weak value when muted.
fn show_lines(ui: &mut egui::Ui, text: &str, active: bool, structured: bool) {
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if structured && let Some((key, value)) = line.split_once(": ") {
            if active {
                ui.label(egui::RichText::new(key).strong());
                ui.label(egui::RichText::new(value));
            } else {
                ui.label(egui::RichText::new(key).weak());
                ui.label(egui::RichText::new(value).weak());
            }
        } else if active {
            ui.label(egui::RichText::new(line).strong());
        } else {
            ui.label(egui::RichText::new(line).weak());
        }
        ui.add_space(4.0);
    }
}
