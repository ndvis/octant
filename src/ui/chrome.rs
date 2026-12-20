//! The bars, modal windows and floating panels around the canvas, in the
//! order the frame needs. The keyboard tests draw the window through
//! `show_chrome` too, so they walk what the app draws.

use crate::app::OctantApp;
use crate::ui::keyboard::regions::{self, Region};
use crate::ui::keyboard::{focus, windows};
use crate::ui::panel_layout::Panel;

/// Draws the top bar, the voice bar while open, else the bottom bar (on
/// a plot with an animated dimension; `plot_shown`: no landing screen),
/// the modal windows, then the floating panels over what is left; returns
/// the canvas rect.
pub fn show_chrome(app: &mut OctantApp, ui: &mut egui::Ui, plot_shown: bool) -> egui::Rect {
    let ctx = ui.ctx().clone();
    // The bars consume space from the remaining area.
    crate::ui::top_bar::show_top_bar(app, ui);
    if app.ui.voice.is_open() {
        crate::ui::voice_bar::show_voice_bar(&mut app.ui.voice, ui);
    } else if plot_shown && app.has_animated_dimension() {
        crate::ui::bottom_bar::show_bottom_bar(app, ui);
    }
    app.run_commands();
    follow_panel_focus(app, &ctx);
    crate::ui::gallery::show_gallery_window(app, &ctx);
    crate::ui::about::show_about_window(app, &ctx);
    crate::ui::export_modal::show_export_modal(app, &ctx);
    crate::ui::keyboard::help::show(app, &ctx);
    crate::ui::plot_type::picker::show_plot_type_picker(app, &ctx);
    // Overlays anchor relative to the remaining canvas rect.
    let canvas_rect = ui.available_rect_before_wrap();
    crate::ui::status::show_loading_hairline(app, &ctx, canvas_rect);
    show_floating_panels(app, &ctx, canvas_rect, plot_shown);
    canvas_rect
}

/// Draws the Variables, Settings and Dimensions panels, then (unless
/// `colorbars` is off, on the landing screen) the colorbars: after the
/// panels, so a colormap hovered in their pickers this frame previews on
/// its layer's colorbar as on the plot. Colorbars sit in the middle
/// order, under the panels, whatever the call order.
pub(crate) fn show_floating_panels(
    app: &mut OctantApp,
    ctx: &egui::Context,
    canvas_rect: egui::Rect,
    colorbars: bool,
) {
    crate::ui::dataset::show_dataset_window(app, ctx, canvas_rect);
    crate::ui::variables_overlay::show_variables_overlay(app, ctx, canvas_rect);
    crate::ui::settings::show_settings_window(app, ctx, canvas_rect);
    crate::ui::variables_panel::show_variable_controls(app, ctx, canvas_rect);
    if colorbars {
        crate::ui::colorbar::show_colorbar_overlay(app, ctx, canvas_rect);
    }
}

/// Focus enters each panel opened since the last call (when keys move
/// it) and returns to what opened each one closed, in order.
pub(crate) fn follow_panel_focus(app: &mut OctantApp, ctx: &egui::Context) {
    for (panel, open) in std::mem::take(&mut app.ui.layout.panel_focus) {
        if !open {
            windows::return_to_opener(ctx, panel.area_id());
            continue;
        }
        windows::remember_opener(ctx, panel.area_id());
        if focus::visible(ctx) {
            regions::enter_when_drawn(ctx, Region::of(panel));
        }
    }
}

/// Takes keyboard focus to `panel`: opens it (focus entering it), moves
/// focus into it when it is open, and closes it when focus already is.
pub(crate) fn go_to_panel(app: &mut OctantApp, ctx: &egui::Context, panel: Panel) {
    if !app.ui.layout.panel_shown(panel) {
        return app.set_panel_open(panel, true);
    }
    if focus::in_area(ctx, panel.area_id()) {
        return app.set_panel_open(panel, false);
    }
    windows::remember_opener(ctx, panel.area_id());
    regions::enter(ctx, Region::of(panel));
}
