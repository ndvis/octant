//! Render pass viewport/scissor clamping and aspect-ratio helpers.

use eframe::egui;

/// Setup viewport and scissor rect on a wgpu RenderPass based on egui Rect and PaintCallbackInfo,
/// guaranteeing that the scissor rect is strictly clamped within render target bounds.
/// Returns false if the render target is empty (e.g. window minimized or asleep), in which case
/// the caller should skip drawing to avoid GPU validation errors.
#[inline]
pub fn setup_viewport_and_scissor(
    rpass: &mut wgpu::RenderPass<'static>,
    rect: &egui::Rect,
    info: &eframe::egui::PaintCallbackInfo,
) -> bool {
    let target_rect = info.viewport_in_pixels();
    let screen_w = info.screen_size_px[0];
    let screen_h = info.screen_size_px[1];
    if target_rect.width_px <= 0
        || target_rect.height_px <= 0
        || screen_w == 0
        || screen_h == 0
        || rect.width() <= 0.0
        || rect.height() <= 0.0
    {
        return false;
    }

    let ppp = info.pixels_per_point;
    let max_screen_w = screen_w as f32;
    let max_screen_h = screen_h as f32;

    let vp_x = (rect.min.x * ppp).round().max(0.0);
    let vp_y = (rect.min.y * ppp).round().max(0.0);
    if vp_x >= max_screen_w || vp_y >= max_screen_h {
        return false;
    }
    let vp_w = (rect.width() * ppp).round().min(max_screen_w - vp_x);
    let vp_h = (rect.height() * ppp).round().min(max_screen_h - vp_y);
    if vp_w < 1.0 || vp_h < 1.0 {
        return false;
    }

    // Scissor Rect MUST be strictly contained within both target and screen bounds.
    let clip_rect = info.clip_rect_in_pixels();
    let target_min_x = target_rect.left_px.max(0);
    let target_min_y = target_rect.top_px.max(0);
    let target_max_x = target_rect
        .left_px
        .saturating_add(target_rect.width_px)
        .min(screen_w as i32);
    let target_max_y = target_rect
        .top_px
        .saturating_add(target_rect.height_px)
        .min(screen_h as i32);
    if target_max_x <= target_min_x || target_max_y <= target_min_y {
        return false;
    }

    let clip_max_x = clip_rect.left_px.saturating_add(clip_rect.width_px);
    let clip_max_y = clip_rect.top_px.saturating_add(clip_rect.height_px);

    let sc_min_x = clip_rect.left_px.clamp(target_min_x, target_max_x) as u32;
    let sc_min_y = clip_rect.top_px.clamp(target_min_y, target_max_y) as u32;
    let sc_max_x = clip_max_x.clamp(target_min_x, target_max_x) as u32;
    let sc_max_y = clip_max_y.clamp(target_min_y, target_max_y) as u32;

    if sc_max_x <= sc_min_x || sc_max_y <= sc_min_y {
        return false;
    }

    rpass.set_viewport(vp_x, vp_y, vp_w, vp_h, 0.0, 1.0);
    rpass.set_scissor_rect(sc_min_x, sc_min_y, sc_max_x - sc_min_x, sc_max_y - sc_min_y);
    true
}

/// Computes viewport aspect ratio from an egui Rect with zero division protection.
#[inline]
pub fn compute_aspect_ratio(rect: &egui::Rect) -> f32 {
    rect.width() / rect.height().max(1.0)
}
