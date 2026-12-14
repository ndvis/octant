//! The voice bar's bottom panel layout: one row above a tablet's width, with
//! text to speech (when a provider is registered) stacked on a second row
//! below it.

use super::VoiceBar;
use super::model_menu::model_menu;
use crate::i18n::{PlaybackKey, tr};
use crate::ui::icons::{Icon, ToolbarButton, UiIconExt};
use crate::ui::keyboard::regions::Region;
use crate::ui::toolbar::roving::{BarNav, Stop};
use crate::voice::{stt, tts};

const BAR_HEIGHT: f32 = 42.0;
/// Below this bar width (a tablet's), text to speech takes a second row.
const STACK_BELOW: f32 = 1024.0;

pub fn show_voice_bar(voice: &mut VoiceBar, ui: &mut egui::Ui) {
    let has_tts = tts::is_available();
    let stacked = has_tts && ui.available_width() < STACK_BELOW;
    let rows = if stacked { 2.0 } else { 1.0 };
    egui::Panel::bottom("octant_voice_bar")
        .exact_size(BAR_HEIGHT * rows)
        .show(ui, |ui| {
            let gaps = ui.spacing().item_spacing.y * (rows - 1.0);
            let row_height = (ui.available_height() - gaps) / rows;
            let mut nav = BarNav::default();
            bar_row(ui, row_height, |ui| {
                show_contents(voice, ui, &mut nav, has_tts && !stacked);
            });
            if stacked {
                bar_row(ui, row_height, |ui| {
                    let right = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(right, |ui| {
                        voice.speech_controls(ui, &mut nav);
                    });
                });
            }
            nav.finish(ui, Region::BottomBar);
        });
}

/// One row of the bar, `height` tall, laid out left to right.
fn bar_row(ui: &mut egui::Ui, height: f32, add: impl FnOnce(&mut egui::Ui)) {
    let size = egui::vec2(ui.available_width(), height);
    let row = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(size, row, add);
}

/// The listening row; with `speech`, text to speech too (else it has a row
/// of its own, or no TTS provider is registered).
fn show_contents(voice: &mut VoiceBar, ui: &mut egui::Ui, nav: &mut BarNav, speech: bool) {
    voice.update(ui.ctx());

    let has_stt = stt::is_available();
    let listening = voice.is_listening();
    if has_stt {
        show_mic_controls(voice, ui, nav, listening);
    }
    voice.command_field(ui);

    let state = if !has_stt {
        ""
    } else if listening {
        tr(PlaybackKey::VoiceListening)
    } else {
        tr(PlaybackKey::VoiceMicOff)
    };
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let close = ui.close_button(tr(PlaybackKey::VoiceCloseHover));
        if close.clicked() {
            voice.toggle();
        }
        nav.push(&close, Stop::Button);
        if speech {
            voice.speech_controls(ui, nav);
        }
        if has_stt && let Some(menu) = model_menu(voice, ui) {
            nav.push(&menu, Stop::Button);
        }
        voice.transcript.show_action(ui);
        let rect = ui.available_rect_before_wrap();
        voice.transcript.show(ui, rect, state);
    });
}

fn show_mic_controls(voice: &mut VoiceBar, ui: &mut egui::Ui, nav: &mut BarNav, listening: bool) {
    let hover = tr(if listening {
        PlaybackKey::VoiceStop
    } else {
        PlaybackKey::VoiceListen
    });
    let mic = ui.add(
        ToolbarButton::new(Icon::Microphone, hover)
            .compact(true)
            .toggled(listening),
    );
    if mic.clicked() {
        if listening {
            voice.stop(ui.input(|i| i.time));
        } else {
            voice.listen();
        }
    }
    nav.push(&mic, Stop::Button);

    let live = listening && !voice.muted();
    voice.pulsar.show(ui, ui.available_height() - 4.0, live);
}
