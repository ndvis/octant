//! Drag, resize, and handle rendering for the ROI crop box.

use crate::export::RoiCropBox;
use crate::ui::slice_gizmo::style::{
    ARM_LEN, ARM_LIT_W, ARM_W, CASING_PAD, GuideColors, HALO_PAD, PILL_MIN_EDGE_LEN,
    draw_styled_edge_pill,
};
use egui::{Pos2, Rect, Stroke, Vec2};

/// Hit radius (points) shared by hover feedback and drag grabbing.
const HIT_RADIUS: f32 = 18.0;

#[cfg(test)]
#[path = "handles_tests.rs"]
mod tests;

/// Which crop handle is hovered or being dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CropHandle {
    Nw,
    Ne,
    Sw,
    Se,
    Top,
    Bottom,
    Left,
    Right,
    Body,
}

fn hit_handle(box_rect: Rect, pos: Pos2, hit_radius: f32) -> Option<CropHandle> {
    let (lt, rt, lb, rb) = (
        box_rect.left_top(),
        box_rect.right_top(),
        box_rect.left_bottom(),
        box_rect.right_bottom(),
    );
    let nearest = |items: [(CropHandle, f32); 4]| {
        items
            .into_iter()
            .filter(|&(_, d)| d <= hit_radius)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(h, _)| h)
    };
    if let Some(h) = nearest([
        (CropHandle::Nw, lt.distance(pos)),
        (CropHandle::Ne, rt.distance(pos)),
        (CropHandle::Sw, lb.distance(pos)),
        (CropHandle::Se, rb.distance(pos)),
    ]) {
        return Some(h);
    }
    let seg = |a: Pos2, b: Pos2| {
        let ab = b - a;
        let t = ((pos - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
        (a + ab * t).distance(pos)
    };
    nearest([
        (CropHandle::Top, seg(lt, rt)),
        (CropHandle::Bottom, seg(lb, rb)),
        (CropHandle::Left, seg(lt, lb)),
        (CropHandle::Right, seg(rt, rb)),
    ])
    .or_else(|| box_rect.contains(pos).then_some(CropHandle::Body))
}

pub fn handle_crop_interaction(
    ui: &mut egui::Ui,
    canvas_rect: Rect,
    box_rect: Rect,
    crop_box: &mut RoiCropBox,
) -> Option<CropHandle> {
    let response = ui.allocate_rect(canvas_rect, egui::Sense::click_and_drag());
    let held_id = response.id.with("crop_held_handle");
    let mut held: Option<CropHandle> = ui.data(|d| d.get_temp(held_id)).flatten();

    if response.drag_started_by(egui::PointerButton::Primary) {
        let origin = ui
            .input(|i| i.pointer.press_origin())
            .or_else(|| response.interact_pointer_pos());
        held = origin.and_then(|pos| hit_handle(box_rect, pos, HIT_RADIUS));
    }

    if response.dragged() {
        if let Some(handle) = held {
            apply_crop_drag(canvas_rect, crop_box, handle, response.drag_delta());
        }
    } else {
        held = None;
    }
    ui.data_mut(|d| d.insert_temp(held_id, held));

    let active = held.or_else(|| {
        response
            .hover_pos()
            .and_then(|pos| hit_handle(box_rect, pos, HIT_RADIUS))
    });
    if let Some(handle) = active {
        let icon = match handle {
            CropHandle::Nw | CropHandle::Se => egui::CursorIcon::ResizeNorthWest,
            CropHandle::Ne | CropHandle::Sw => egui::CursorIcon::ResizeNorthEast,
            CropHandle::Top | CropHandle::Bottom => egui::CursorIcon::ResizeVertical,
            CropHandle::Left | CropHandle::Right => egui::CursorIcon::ResizeHorizontal,
            CropHandle::Body => egui::CursorIcon::Grab,
        };
        ui.output_mut(|o| o.cursor_icon = icon);
    }
    active
}

fn apply_crop_drag(canvas_rect: Rect, crop_box: &mut RoiCropBox, handle: CropHandle, delta: Vec2) {
    let norm_dx = delta.x / canvas_rect.width();
    let norm_dy = delta.y / canvas_rect.height();
    match handle {
        CropHandle::Body => {
            shift_box(crop_box, norm_dx, norm_dy);
            return;
        }
        CropHandle::Nw => {
            crop_box.u_min += norm_dx;
            crop_box.v_min += norm_dy;
        }
        CropHandle::Ne => {
            crop_box.u_max += norm_dx;
            crop_box.v_min += norm_dy;
        }
        CropHandle::Sw => {
            crop_box.u_min += norm_dx;
            crop_box.v_max += norm_dy;
        }
        CropHandle::Se => {
            crop_box.u_max += norm_dx;
            crop_box.v_max += norm_dy;
        }
        CropHandle::Top => crop_box.v_min += norm_dy,
        CropHandle::Bottom => crop_box.v_max += norm_dy,
        CropHandle::Left => crop_box.u_min += norm_dx,
        CropHandle::Right => crop_box.u_max += norm_dx,
    }
    fit_aspect(crop_box, canvas_rect);
}

/// Fits the box's height to its aspect preset (if any) about its center,
/// on a canvas of `canvas_rect`'s size.
pub(super) fn fit_aspect(crop_box: &mut RoiCropBox, canvas_rect: Rect) {
    if let Some(target_ratio) = crop_box.aspect.ratio() {
        let cur_w = (crop_box.u_max - crop_box.u_min) * canvas_rect.width();
        let target_h = (cur_w / target_ratio) / canvas_rect.height();
        let center_v = (crop_box.v_min + crop_box.v_max) * 0.5;
        crop_box.v_min = (center_v - target_h * 0.5).max(0.0);
        crop_box.v_max = (center_v + target_h * 0.5).min(1.0);
    }
}

/// Moves the box by canvas fractions, kept whole inside the canvas.
pub(super) fn shift_box(crop_box: &mut RoiCropBox, du: f32, dv: f32) {
    let w = crop_box.u_max - crop_box.u_min;
    let h = crop_box.v_max - crop_box.v_min;
    crop_box.u_min = (crop_box.u_min + du).clamp(0.0, 1.0 - w);
    crop_box.u_max = crop_box.u_min + w;
    crop_box.v_min = (crop_box.v_min + dv).clamp(0.0, 1.0 - h);
    crop_box.v_max = crop_box.v_min + h;
}

pub fn draw_crop_handles(
    painter: &egui::Painter,
    box_rect: Rect,
    colors: GuideColors,
    active: Option<CropHandle>,
) {
    draw_corner_brackets(painter, box_rect, colors, active);
    draw_edge_pills(painter, box_rect, colors, active);
}

fn draw_corner_brackets(
    painter: &egui::Painter,
    box_rect: Rect,
    colors: GuideColors,
    active: Option<CropHandle>,
) {
    let arm_x = ARM_LEN.min(0.5 * box_rect.width());
    let arm_y = ARM_LEN.min(0.5 * box_rect.height());
    for &(handle, corner, dx, dy) in &[
        (CropHandle::Nw, box_rect.left_top(), 1.0, 1.0),
        (CropHandle::Ne, box_rect.right_top(), -1.0, 1.0),
        (CropHandle::Sw, box_rect.left_bottom(), 1.0, -1.0),
        (CropHandle::Se, box_rect.right_bottom(), -1.0, -1.0),
    ] {
        let lit = active == Some(handle);
        let width = if lit { ARM_LIT_W } else { ARM_W };
        let pad = if lit { HALO_PAD } else { CASING_PAD };
        let draw_corner = |stroke: Stroke| {
            painter.line_segment(
                [corner, egui::pos2(corner.x + dx * arm_x, corner.y)],
                stroke,
            );
            painter.line_segment(
                [corner, egui::pos2(corner.x, corner.y + dy * arm_y)],
                stroke,
            );
            painter.circle_filled(corner, 0.5 * stroke.width, stroke.color);
        };
        draw_corner(Stroke::new(width + 2.0 * pad, colors.backdrop(lit)));
        draw_corner(Stroke::new(width, colors.stroke_color(true, lit)));
    }
}

fn draw_edge_pills(
    painter: &egui::Painter,
    box_rect: Rect,
    colors: GuideColors,
    active: Option<CropHandle>,
) {
    let edges = [
        (
            CropHandle::Top,
            egui::pos2(box_rect.center().x, box_rect.top()),
            box_rect.width(),
            Vec2::X,
        ),
        (
            CropHandle::Bottom,
            egui::pos2(box_rect.center().x, box_rect.bottom()),
            box_rect.width(),
            Vec2::X,
        ),
        (
            CropHandle::Left,
            egui::pos2(box_rect.left(), box_rect.center().y),
            box_rect.height(),
            Vec2::Y,
        ),
        (
            CropHandle::Right,
            egui::pos2(box_rect.right(), box_rect.center().y),
            box_rect.height(),
            Vec2::Y,
        ),
    ];
    for (handle, pos, span, dir) in edges {
        if span >= PILL_MIN_EDGE_LEN {
            draw_styled_edge_pill(painter, pos, dir, colors, true, active == Some(handle));
        }
    }
}
