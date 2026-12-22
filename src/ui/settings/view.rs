use super::GROUP_GAP;
use super::support::OptionSupport;
use crate::app::OctantApp;
use crate::i18n::{ColormapKey, Key, PlotOptionsKey, SettingsKey as K, tr};
use crate::plots::PlotType;
use crate::ui::axes::{AxisStyle, MinorPlacement};
use crate::ui::flow_row::{SliderLabel, labeled_slider};
use crate::ui::icons::{Icon, UiIconExt};
use crate::ui::number_input::LocalizedInput;

/// One row of toggles (the heatmap's aspect ratio, the 3D camera, hover
/// card and scale bar), the slicer's mode row and its options' row, the axes
/// and the colorbars' box transparency while one shows, each group set apart.
pub(crate) fn show_view_controls(app: &mut OctantApp, ui: &mut egui::Ui, support: &OptionSupport) {
    toggles_row(app, ui, support);
    ui.add_space(GROUP_GAP);
    super::camera_motion::show_camera_motion(app, ui);
    if support.camera.is_yes() && app.effective_canvas_plot_type() == PlotType::Sphere {
        ui.add_space(GROUP_GAP);
        sphere_tilt_row(app, ui);
    }
    if support.slice.is_yes() {
        ui.add_space(GROUP_GAP);
        ui.horizontal_wrapped(|ui| super::slicer::show_slicer(app, ui));
        super::slicer::show_slicer_options(app, ui, support.coastlines.is_yes());
    }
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
            SliderLabel::After(tr(ColormapKey::BoxTransparency)),
            egui::Slider::new(&mut app.ui.layout.colorbar_transparency, 0.0..=1.0)
                .localized()
                .custom_formatter(|n, _| format!("{:.0}%", n * 100.0)),
        );
    }
}

/// The aspect ratio, 3D camera, hover card and scale bar, as
/// far as the plot uses them, wrapping within the panel.
fn toggles_row(app: &mut OctantApp, ui: &mut egui::Ui, support: &OptionSupport) {
    ui.horizontal_wrapped(|ui| {
        if support.aspect_ratio.is_yes() {
            toggle(
                ui,
                &mut app.ui.layout.enforce_data_aspect_ratio,
                PlotOptionsKey::AspectRatio,
                PlotOptionsKey::AspectRatioHover,
            );
        }
        if support.camera.is_yes() {
            let rotate = &mut app.view.nav.sphere_auto_rotate;
            ui.selectable_label(*rotate, tr(K::AutoRotate))
                .clicked()
                .then(|| *rotate = !*rotate);
            if ui
                .icon_button(Icon::Reset, tr(K::ResetView))
                .on_hover_text(tr(K::ResetViewHover))
                .clicked()
            {
                app.view.nav.reset_3d_camera();
            }
        }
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

/// Sphere surface tilt (`0°`–`78°`) and heading (`-180°`–`180°`).
pub(crate) fn sphere_tilt_row(app: &mut OctantApp, ui: &mut egui::Ui) {
    let mut heading_deg = app.view.nav.sphere_heading.to_degrees().rem_euclid(360.0);
    if heading_deg > 180.0 {
        heading_deg -= 360.0;
    }
    let heading_resp = labeled_slider(
        ui,
        "sphere_heading",
        SliderLabel::Before(tr(K::SphereHeading)),
        egui::Slider::new(&mut heading_deg, -180.0..=180.0)
            .clamping(egui::SliderClamping::Edits)
            .suffix("°")
            .fixed_decimals(1)
            .localized(),
    );
    if heading_resp
        .on_hover_text(tr(K::SphereHeadingHover))
        .changed()
    {
        app.view.nav.motion.cancel();
        app.view.nav.sphere_heading = heading_deg.to_radians().rem_euclid(std::f32::consts::TAU);
    }

    let max_deg = crate::plots::camera::MAX_SPHERE_TILT.to_degrees().round();
    let mut deg = app.view.nav.sphere_tilt.to_degrees().clamp(0.0, max_deg);
    let response = labeled_slider(
        ui,
        "sphere_tilt",
        SliderLabel::Before(tr(K::SphereTilt)),
        egui::Slider::new(&mut deg, 0.0..=max_deg)
            .clamping(egui::SliderClamping::Edits)
            .suffix("°")
            .fixed_decimals(0)
            .localized(),
    );
    if response.on_hover_text(tr(K::SphereTiltHover)).changed() {
        app.view.nav.motion.cancel();
        app.view.nav.sphere_tilt = deg
            .to_radians()
            .clamp(0.0, crate::plots::camera::MAX_SPHERE_TILT);
    }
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
fn toggle(ui: &mut egui::Ui, on: &mut bool, label: impl Into<Key>, hover: impl Into<Key>) {
    if ui
        .selectable_label(*on, tr(label))
        .on_hover_text(tr(hover))
        .clicked()
    {
        *on = !*on;
    }
}
