//! The voice bar's bottom panel layout.

use super::VoiceBar;
use super::model_menu::model_menu;
use crate::i18n::{PlaybackKey, tr};
use crate::ui::icons::{Icon, ToolbarButton, UiIconExt};
use crate::ui::keyboard::regions::Region;
use crate::ui::toolbar::roving::{BarNav, Stop};

const BAR_HEIGHT: f32 = 42.0;

pub fn show_voice_bar(voice: &mut VoiceBar, ui: &mut egui::Ui) {
    egui::Panel::bottom("octant_voice_bar")
        .exact_size(BAR_HEIGHT)
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| show_contents(voice, ui));
        });
}

fn show_contents(voice: &mut VoiceBar, ui: &mut egui::Ui) {
    voice.update(ui.ctx());
    let mut nav = BarNav::default();

    let listening = voice.is_listening();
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

    voice
        .pulsar
        .show(ui, ui.available_height() - 4.0, listening);
    voice.command_field(ui);

    let state = tr(if listening {
        PlaybackKey::VoiceListening
    } else {
        PlaybackKey::VoiceMicOff
    });
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let close = ui.close_button(tr(PlaybackKey::VoiceCloseHover));
        if close.clicked() {
            voice.toggle();
        }
        nav.push(&close, Stop::Button);
        nav.push(&model_menu(voice, ui), Stop::Button);
        voice.transcript.show_action(ui);
        let rect = ui.available_rect_before_wrap();
        voice.transcript.show(ui, rect, state);
    });
    nav.finish(ui, Region::BottomBar);
}
