//! Review sheet: `cargo test --lib voice_bar_sheet -- --ignored` writes
//! `target/icon_sheets/voice_bar_{wide,narrow}.png` (dark theme top, light
//! theme bottom): one row above a tablet's width, text to speech on a second
//! row below it.

use super::{VoiceBar, show_voice_bar};
use crate::ui::test_render::theme_sheet;
use egui::vec2;

#[test]
#[ignore = "writes review images to target/icon_sheets"]
fn voice_bar_sheet() {
    for (name, width) in [
        ("voice_bar_wide.png", 1280.0),
        ("voice_bar_narrow.png", 800.0),
    ] {
        theme_sheet(name, vec2(width, 110.0), 1.5, |ctx| {
            let mut bar = VoiceBar::default();
            let screen = egui::UiBuilder::new().max_rect(ctx.content_rect());
            let mut ui = egui::Ui::new(ctx.clone(), egui::Id::unique("voice_bar_sheet"), screen);
            show_voice_bar(&mut bar, &mut ui);
        });
    }
}

/// `target/icon_sheets/voice_conversation.png`: the conversation panel with
/// a described variable's answer, its details open.
#[test]
#[ignore = "writes review images to target/icon_sheets"]
fn voice_conversation_sheet() {
    theme_sheet("voice_conversation.png", vec2(400.0, 460.0), 1.5, |ctx| {
        let mut bar = VoiceBar::default();
        bar.answered(super::Answer {
            shown: "sst - sea surface temperature [K]\ntime (3): 2020-01-01 - 2020-01-03\ncomment: c\nsource: s".into(),
            spoken: "sst, sea surface temperature, K. time, 3 values, from 2020-01-01 to 2020-01-03.".into(),
            spoken_all: String::new(),
            read_now: false,
        });
        bar.speech.details_open = true;
        egui::Area::new(egui::Id::unique("voice_conversation_sheet"))
            .fixed_pos(egui::pos2(8.0, 8.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(360.0);
                    bar.conversation_panel(ui);
                });
            });
    });
}
