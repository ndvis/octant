//! Interactive Region of Interest (ROI) crop overlay and guide lines.

pub mod handles;
pub mod keys;
pub mod toolbar;

pub use toolbar::CropOverlayAction;

use crate::export::RoiCropBox;
use crate::ui::slice_gizmo::style::{CASING_PAD, EDGE_W, GuideColors};
use egui::{Rect, Stroke};
use handles::{draw_crop_handles, handle_crop_interaction};
use toolbar::render_crop_toolbar;

/// Renders the interactive Region of Interest (ROI) crop box and guiding lines on top of the canvas.
pub fn show_crop_overlay(
    ui: &mut egui::Ui,
    canvas_rect: Rect,
    crop_box: &mut RoiCropBox,
    is_open: &mut bool,
) -> Option<CropOverlayAction> {
    if !*is_open || canvas_rect.width() <= 10.0 || canvas_rect.height() <= 10.0 {
        return None;
    }

    crop_box.clamp_bounds();
    let visuals = ui.visuals();
    let colors = GuideColors::of(visuals);
    let mask_color = egui::Color32::from_black_alpha(if visuals.dark_mode { 150 } else { 80 });
    let grid_stroke = Stroke::new(1.0, colors.idle.gamma_multiply(0.25));
    let box_rect = Rect::from_min_max(
        egui::pos2(
            canvas_rect.left() + crop_box.u_min * canvas_rect.width(),
            canvas_rect.top() + crop_box.v_min * canvas_rect.height(),
        ),
        egui::pos2(
            canvas_rect.left() + crop_box.u_max * canvas_rect.width(),
            canvas_rect.top() + crop_box.v_max * canvas_rect.height(),
        ),
    );
    let painter = ui.painter().with_clip_rect(canvas_rect);

    draw_outer_mask(&painter, canvas_rect, box_rect, mask_color);
    draw_thirds_grid(&painter, box_rect, grid_stroke);

    let active = handle_crop_interaction(ui, canvas_rect, box_rect, crop_box);

    let border_casing = Stroke::new(EDGE_W + 2.0 * CASING_PAD, colors.backdrop(false));
    painter.rect_stroke(box_rect, 0.0, border_casing, egui::StrokeKind::Middle);
    painter.rect_stroke(
        box_rect,
        0.0,
        Stroke::new(EDGE_W, colors.idle),
        egui::StrokeKind::Middle,
    );

    draw_crop_handles(&painter, box_rect, colors, active);
    render_crop_toolbar(ui, canvas_rect, box_rect, crop_box, is_open, colors.hover)
}

fn draw_outer_mask(
    painter: &egui::Painter,
    canvas_rect: Rect,
    box_rect: Rect,
    mask_color: egui::Color32,
) {
    let regions = [
        Rect::from_min_max(
            canvas_rect.min,
            egui::pos2(canvas_rect.right(), box_rect.top()),
        ),
        Rect::from_min_max(
            egui::pos2(canvas_rect.left(), box_rect.bottom()),
            canvas_rect.max,
        ),
        Rect::from_min_max(
            egui::pos2(canvas_rect.left(), box_rect.top()),
            egui::pos2(box_rect.left(), box_rect.bottom()),
        ),
        Rect::from_min_max(
            egui::pos2(box_rect.right(), box_rect.top()),
            egui::pos2(canvas_rect.right(), box_rect.bottom()),
        ),
    ];
    for r in regions {
        painter.rect_filled(r, 0.0, mask_color);
    }
}

fn draw_thirds_grid(painter: &egui::Painter, box_rect: Rect, stroke: Stroke) {
    let w_third = box_rect.width() / 3.0;
    let h_third = box_rect.height() / 3.0;
    for i in [1.0, 2.0] {
        painter.line_segment(
            [
                egui::pos2(box_rect.left() + i * w_third, box_rect.top()),
                egui::pos2(box_rect.left() + i * w_third, box_rect.bottom()),
            ],
            stroke,
        );
        painter.line_segment(
            [
                egui::pos2(box_rect.left(), box_rect.top() + i * h_third),
                egui::pos2(box_rect.right(), box_rect.top() + i * h_third),
            ],
            stroke,
        );
    }
}
