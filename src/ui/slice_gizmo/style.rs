//! Theme-adaptive Octant instrument colors, zoom-invariant stroke metrics, and
//! shared edge-pill drawing for both the slicer gizmo and the ROI crop overlay.

use crate::ui::icons::IconTone;
use egui::{Color32, Pos2, Rect, Stroke, Vec2, Visuals};

/// Zoom-invariant logical point metrics shared by Box, Planes, and Crop guides.
pub const EDGE_W: f32 = 1.5;
pub const EDGE_LIT_W: f32 = 2.25;
pub const HIDDEN_W: f32 = 1.25;
pub const HIDDEN_LIT_W: f32 = 1.75;
pub const REF_W: f32 = 1.0;
pub const ARM_LEN: f32 = 16.0;
pub const ARM_W: f32 = 2.5;
pub const ARM_LIT_W: f32 = 3.25;
/// Edge pill length and thickness (points).
pub const PILL_LEN: f32 = 28.0;
pub const PILL_W: f32 = 4.0;
/// Subtle contrast casing padding on each side of an idle visible guide.
pub const CASING_PAD: f32 = 0.75;
/// Halo padding on each side of a hovered or actively dragged guide.
pub const HALO_PAD: f32 = 1.25;
/// Screen-space dash and gap lengths (points) for hidden active edges.
pub const DASH_LEN: f32 = 4.0;
pub const DASH_GAP: f32 = 4.0;
/// Sparser dash rhythm (points) for the non-interactive reference wireframe.
pub const REF_DASH_LEN: f32 = 2.5;
pub const REF_DASH_GAP: f32 = 5.5;
/// Shortest projected edge length (points) that still shows a center pill.
pub const PILL_MIN_EDGE_LEN: f32 = PILL_LEN + 8.0;

/// Alpha factor for back-facing (hidden) guides, idle vs hovered.
const HIDDEN_ALPHA: f32 = 0.42;
const HIDDEN_LIT_ALPHA: f32 = 0.85;

/// Colors for Box, Planes, and Crop guides, adapted to Octant's dark and light
/// themes: cool theme-neutral when idle, `IconTone::Accent` when hovered or dragged.
#[derive(Clone, Copy, Debug)]
pub struct GuideColors {
    pub idle: Color32,
    pub hover: Color32,
    idle_outline: Color32,
    hover_outline: Color32,
    casing: Color32,
    halo: Color32,
}

impl GuideColors {
    /// Builds theme-adaptive monochrome instrument colors from `visuals`.
    pub fn of(visuals: &Visuals) -> Self {
        let idle = visuals.widgets.inactive.fg_stroke.color;
        let hover = IconTone::Accent.color(visuals);
        let (casing_alpha, halo_alpha) = if visuals.dark_mode {
            (0.55, 0.75)
        } else {
            (0.70, 0.85)
        };
        Self {
            idle,
            hover,
            idle_outline: visuals.panel_fill,
            hover_outline: visuals.strong_text_color(),
            casing: visuals.panel_fill.gamma_multiply(casing_alpha),
            halo: visuals.panel_fill.gamma_multiply(halo_alpha),
        }
    }

    /// Foreground stroke color for a guide segment, front- or back-facing, lit or not.
    pub fn stroke_color(self, shown: bool, lit: bool) -> Color32 {
        let base = if lit { self.hover } else { self.idle };
        if shown {
            base
        } else {
            base.gamma_multiply(if lit { HIDDEN_LIT_ALPHA } else { HIDDEN_ALPHA })
        }
    }

    /// Pill fill and outline colors, dimmed when the edge is back-facing.
    pub fn pill_colors(self, shown: bool, lit: bool) -> (Color32, Color32) {
        let fill = self.stroke_color(shown, lit);
        let base_outline = if lit {
            self.hover_outline
        } else {
            self.idle_outline
        };
        let outline = if shown {
            base_outline
        } else {
            base_outline.gamma_multiply(if lit { HIDDEN_LIT_ALPHA } else { HIDDEN_ALPHA })
        };
        (fill, outline)
    }

    /// Backdrop stroke color: stronger halo when lit, subtle contrast casing when idle.
    pub fn backdrop(self, lit: bool) -> Color32 {
        if lit { self.halo } else { self.casing }
    }
}

/// Muted color for the non-interactive full-domain `[0..1]^3` reference wireframe.
pub fn reference_color(visuals: &Visuals) -> Color32 {
    visuals.weak_text_color().gamma_multiply(0.40)
}

/// Draws a draggable edge pill along unit direction `dir` with its backdrop
/// casing/halo and theme-adapted fill/outline, shared by `crop_overlay` and
/// `slice_gizmo`.
pub fn draw_styled_edge_pill(
    painter: &egui::Painter,
    pos: Pos2,
    dir: Vec2,
    colors: GuideColors,
    shown: bool,
    lit: bool,
) {
    let pad = if lit { HALO_PAD } else { CASING_PAD };
    if shown || lit {
        let half = dir * (0.5 * PILL_LEN + pad);
        let bg_w = PILL_W + 2.0 * (1.0 + pad);
        painter.line_segment([pos - half, pos + half], (bg_w, colors.backdrop(lit)));
    }
    let (fill, outline) = colors.pill_colors(shown, lit);
    let rect = Rect::from_center_size(pos, Vec2::new(PILL_LEN, PILL_W));
    let pill = egui::epaint::RectShape::new(
        rect,
        2.0,
        fill,
        Stroke::new(1.0, outline),
        egui::StrokeKind::Outside,
    );
    painter.add(pill.with_angle(dir.y.atan2(dir.x)));
}
