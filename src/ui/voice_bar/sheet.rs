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
