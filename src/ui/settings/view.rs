use super::GROUP_GAP;
use super::support::OptionSupport;
use crate::app::OctantApp;
use crate::i18n::{ColormapKey, Key, SettingsKey as K, tr};
use crate::ui::axes::{AxisStyle, MinorPlacement};
use crate::ui::flow_row::{SliderLabel, labeled_slider};
use crate::ui::number_input::LocalizedInput;

/// View section controls organized into three logical groups:
/// Camera (navigation, framing, motion), Guides (canvas HUD, axes/graticule,
/// colorbar backdrop), and Slicer (interactive clipping).
pub(crate) fn show_view_controls(app: &mut OctantApp, ui: &mut egui::Ui, support: &OptionSupport) {
    sub_header(ui, tr(K::ViewCamera));
    super::camera::show_camera_controls(app, ui, support);

    ui.add_space(GROUP_GAP);
    sub_header(ui, tr(K::ViewGuides));
    guides_controls(app, ui, support);

    if support.slice.is_yes() {
        ui.add_space(GROUP_GAP);
        ui.horizontal_wrapped(|ui| super::slicer::show_slicer(app, ui));
        super::slicer::show_slicer_options(app, ui, support.coastlines.is_yes());
    }
}

/// Muted sub-group title inside the View section.
fn sub_header(ui: &mut egui::Ui, title: &str) {
    ui.label(egui::RichText::new(title).small().weak());
}

/// Canvas HUD toggles (hover card, scale bar, compass), 2D axes/graticule,
/// and the colorbar backdrop transparency slider.
fn guides_controls(app: &mut OctantApp, ui: &mut egui::Ui, support: &OptionSupport) {
    hud_toggles_row(app, ui, support);
    if support.axes.is_yes() {
        ui.add_space(GROUP_GAP);
        let plot_type = app.effective_canvas_plot_type();
        if app.graticule_reprojection(plot_type).is_some() {
            graticule_controls(&mut app.ui.layout.axis_style, ui);
        } else {
            axis_controls(&mut app.ui.layout.axis_style, ui);
        }
    }
    let colorbars = app
        .layers
        .iter()
        .any(|l| l.colorbar.shown && crate::ui::colorbar::can_show(app, l.id()));
    if colorbars {
        ui.add_space(GROUP_GAP);
        labeled_slider(
            ui,
            "colorbar_transparency",
            SliderLabel::Before(tr(ColormapKey::BoxTransparency)),
            egui::Slider::new(&mut app.ui.layout.colorbar_transparency, 0.0..=1.0)
                .localized()
                .custom_formatter(|n, _| format!("{:.0}%", n * 100.0)),
        )
        .on_hover_text(tr(ColormapKey::BoxTransparencyHover));
    }
}

/// Canvas HUD toggles: hover card, scale bar, and compass.
fn hud_toggles_row(app: &mut OctantApp, ui: &mut egui::Ui, support: &OptionSupport) {
    ui.horizontal_wrapped(|ui| {
        let hover_card = app.ui.layout.show_hover_card;
        toggle(
            ui,
            &mut app.ui.layout.show_hover_card,
            K::HoverCard,
            if hover_card {
                K::HideHoverCardHover
            } else {
                K::ShowHoverCardHover
            },
        );
        if support.scale_bar.is_yes() {
            let shown = app.ui.layout.show_scale_bar;
            toggle(
                ui,
                &mut app.ui.layout.show_scale_bar,
                K::ScaleBar,
                if shown {
                    K::HideScaleBarHover
                } else {
                    K::ShowScaleBarHover
                },
            );
        }
        if support.compass.is_yes() {
            let plot_type = app.effective_canvas_plot_type();
            let shown = app.ui.layout.compass_shown(plot_type);
            toggle(
                ui,
                app.ui.layout.compass_shown_mut(plot_type),
                K::Compass,
                if shown {
                    K::HideCompassHover
                } else {
                    K::ShowCompassHover
                },
            );
        }
    });
}

/// The axes' major and minor rows: ticks and grid lines each on or off, and
/// on the minor row where minors go.
fn axis_controls(style: &mut AxisStyle, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr(K::AxisMajor));
        toggle(ui, &mut style.major_ticks, K::AxisTicks, K::AxisTicksHover);
        toggle(ui, &mut style.major_grid, K::AxisGrid, K::AxisGridHover);
        backdrop_toggle(style, ui);
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(tr(K::AxisMinor));
        toggle(ui, &mut style.minor_ticks, K::AxisTicks, K::AxisTicksHover);
        toggle(ui, &mut style.minor_grid, K::AxisGrid, K::AxisGridHover);
        if style.minors().is_some() {
            minor_placement(style, ui);
        }
    });
}

/// The graticule's row, in place of the axes' rows while it replaces them.
fn graticule_controls(style: &mut AxisStyle, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr(K::AxisGraticule));
        toggle(ui, &mut style.graticule_grid, K::AxisGrid, K::AxisGridHover);
        backdrop_toggle(style, ui);
    });
}

/// The labels' backdrop on or off.
fn backdrop_toggle(style: &mut AxisStyle, ui: &mut egui::Ui) {
    let (on, label, hover) = (
        &mut style.label_backdrop,
        K::AxisBackdrop,
        K::AxisBackdropHover,
    );
    toggle(ui, on, label, hover);
}

/// Where minor ticks and grid lines go: cell centers or round values.
fn minor_placement(style: &mut AxisStyle, ui: &mut egui::Ui) {
    let placement = |p| match p {
        MinorPlacement::Cells => (K::MinorCells, K::MinorCellsHover),
        MinorPlacement::Round => (K::MinorRound, K::MinorRoundHover),
    };
    egui::ComboBox::from_id_salt("minor_placement")
        .selected_text(tr(placement(style.minor_placement).0))
        .show_ui(ui, |ui| {
            for p in [MinorPlacement::Cells, MinorPlacement::Round] {
                let (label, hover) = placement(p);
                ui.selectable_value(&mut style.minor_placement, p, tr(label))
                    .on_hover_text(tr(hover));
            }
        });
}

/// A selectable label flipping `on`.
pub(super) fn toggle(
    ui: &mut egui::Ui,
    on: &mut bool,
    label: impl Into<Key>,
    hover: impl Into<Key>,
) {
    if ui
        .selectable_label(*on, tr(label))
        .on_hover_text(tr(hover))
        .clicked()
    {
        *on = !*on;
    }
}
