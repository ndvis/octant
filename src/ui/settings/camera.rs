//! Camera group inside Settings > View: framing/orbit toggles, smooth motion
//! toggle + collapsed Advanced physics parameters, and Sphere heading/tilt.

use crate::app::{CameraMotionParams, OctantApp};
use crate::i18n::{CommonKey, PlotOptionsKey, SettingsKey as K, tr};
use crate::plots::PlotType;
use crate::ui::flow_row::{SliderLabel, labeled_slider};
use crate::ui::icons::{Icon, IconSize, ToolbarButton, UiIconExt};
use crate::ui::number_input::LocalizedInput;
use std::ops::RangeInclusive;

use super::support::OptionSupport;
use super::view::toggle;

/// Shows the Camera group: framing/3D actions + Smooth toggle, Sphere
/// heading/tilt sliders, and (when Smooth is on) the collapsed Advanced section.
pub(super) fn show_camera_controls(
    app: &mut OctantApp,
    ui: &mut egui::Ui,
    support: &OptionSupport,
) {
    camera_actions_row(app, ui, support);
    if support.camera.is_yes() && app.effective_canvas_plot_type() == PlotType::Sphere {
        sphere_tilt_row(app, ui);
    }
    if !app.view.nav.motion.params.enabled {
        return;
    }
    egui::CollapsingHeader::new(tr(K::CameraMotionAdvanced))
        .id_salt("camera_motion_advanced")
        .default_open(false)
        .show(ui, |ui| {
            show_advanced_sliders(&mut app.view.nav.motion.params, ui);
        });
}

fn camera_actions_row(app: &mut OctantApp, ui: &mut egui::Ui, support: &OptionSupport) {
    let mut smooth = app.view.nav.motion.params.enabled;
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
        if ui
            .selectable_label(smooth, tr(K::SmoothCamera))
            .on_hover_text(tr(K::SmoothCameraHover))
            .clicked()
        {
            smooth = !smooth;
        }
    });
    if smooth != app.view.nav.motion.params.enabled {
        app.view.nav.motion.params.enabled = smooth;
        if !smooth {
            app.view.nav.motion.cancel();
        }
    }
}

/// Sphere heading (`-180°`–`180°`) and horizon tilt (`0°`–`78°`).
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

fn show_advanced_sliders(p: &mut CameraMotionParams, ui: &mut egui::Ui) {
    let defaults = CameraMotionParams::default();
    if *p != defaults {
        let reset = ToolbarButton::new(Icon::Reset, tr(CommonKey::Reset))
            .compact(true)
            .icon_size(IconSize::Sm);
        if ui.add(reset).clicked() {
            *p = defaults;
        }
    }
    let values = [
        &mut p.coast_tau,
        &mut p.zoom_tau,
        &mut p.velocity_ema,
        &mut p.min_coast_speed,
        &mut p.max_coast_speed,
        &mut p.release_pause_ms,
        &mut p.tween_duration,
    ];
    for (value, (label, range, suffix, decimals)) in values.into_iter().zip(SLIDERS) {
        slider(ui, label, value, range, suffix, decimals);
    }
}

/// Label, range, unit and decimals of each Advanced slider, in `values` order.
const SLIDERS: [(K, RangeInclusive<f32>, &str, usize); 7] = [
    (K::MotionCoastTau, 0.02..=0.60, " s", 2),
    (K::MotionZoomTau, 0.0..=0.25, " s", 3),
    (K::MotionVelocityEma, 0.05..=1.0, "", 2),
    (K::MotionMinSpeed, 1.0..=100.0, " pt/s", 0),
    (K::MotionMaxSpeed, 500.0..=10000.0, " pt/s", 0),
    (K::MotionReleasePause, 0.0..=250.0, " ms", 0),
    (K::MotionTweenDuration, 0.05..=1.0, " s", 2),
];

fn slider(
    ui: &mut egui::Ui,
    label: K,
    value: &mut f32,
    range: RangeInclusive<f32>,
    suffix: &'static str,
    decimals: usize,
) {
    let s = egui::Slider::new(value, range)
        .fixed_decimals(decimals)
        .suffix(suffix)
        .localized();
    labeled_slider(
        ui,
        ("camera_motion", label),
        SliderLabel::Before(tr(label)),
        s,
    );
}
