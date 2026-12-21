//! Smooth camera toggle and collapsed Advanced physics parameters in Settings > View.

use crate::app::{CameraMotionParams, OctantApp};
use crate::i18n::{CommonKey, SettingsKey as K, tr};
use crate::ui::flow_row::{SliderLabel, labeled_slider};
use crate::ui::icons::{Icon, IconSize, ToolbarButton};
use crate::ui::number_input::LocalizedInput;
use std::ops::RangeInclusive;

/// Shows the Smooth camera toggle and, when enabled, a collapsed Advanced
/// section containing all low-level inertia, damping, and transition sliders.
pub(super) fn show_camera_motion(app: &mut OctantApp, ui: &mut egui::Ui) {
    let mut enabled = app.view.nav.motion.params.enabled;
    ui.horizontal_wrapped(|ui| {
        if ui
            .selectable_label(enabled, tr(K::SmoothCamera))
            .on_hover_text(tr(K::SmoothCameraHover))
            .clicked()
        {
            enabled = !enabled;
        }
    });
    if enabled != app.view.nav.motion.params.enabled {
        app.view.nav.motion.params.enabled = enabled;
        if !enabled {
            app.view.nav.motion.cancel();
        }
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
