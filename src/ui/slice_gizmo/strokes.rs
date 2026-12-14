//! Zoom-invariant screen-space strokes for the slicer's Box and Planes gizmos:
//! solid visible edges with contrast casing, dashed hidden/reference edges,
//! adaptive edge pills, and L-bracket corners.

use super::guide::{Guide, Polyline, SEGMENTS};
use super::handles::Handle;
use super::space::Space;
use super::style::{
    ARM_LEN, ARM_LIT_W, ARM_W, CASING_PAD, DASH_GAP, DASH_LEN, EDGE_LIT_W, EDGE_W, GuideColors,
    HALO_PAD, HIDDEN_LIT_W, HIDDEN_W, PILL_MIN_EDGE_LEN, REF_DASH_GAP, REF_DASH_LEN, REF_W,
    draw_styled_edge_pill,
};
use crate::app::Slicer;
use egui::{Color32, Painter, Stroke};

/// Draws a clipped polyline's visible (solid) or hidden (dashed) segments.
/// Passing `front_only = true` draws only camera-facing segments (with contrast
/// casing); `front_only = false` draws only back-facing dashed segments.
pub fn edge_pass(
    p: &Painter,
    line: &Polyline,
    shown: impl Fn(f32) -> bool,
    front_only: bool,
    lit: bool,
    c: GuideColors,
) {
    if front_only {
        let width = if lit { EDGE_LIT_W } else { EDGE_W };
        let pad = if lit { HALO_PAD } else { CASING_PAD };
        let backdrop = Stroke::new(width + 2.0 * pad, c.backdrop(lit));
        let fg = Stroke::new(width, c.stroke_color(true, lit));
        for seg in line.iter_segments() {
            if shown(seg.t_at(0.5)) {
                p.line_segment([seg.a, seg.b], backdrop);
            }
        }
        for seg in line.iter_segments() {
            if shown(seg.t_at(0.5)) {
                p.line_segment([seg.a, seg.b], fg);
            }
        }
        return;
    }
    let width = if lit { HIDDEN_LIT_W } else { HIDDEN_W };
    let dash = (DASH_LEN, DASH_GAP);
    if lit {
        let halo = Stroke::new(width + 2.0 * HALO_PAD, c.backdrop(true));
        trace_dashed(p, line, |t| !shown(t), dash, halo);
    }
    let fg = Stroke::new(width, c.stroke_color(false, lit));
    trace_dashed(p, line, |t| !shown(t), dash, fg);
}

/// Draws a non-interactive reference domain wireframe edge (constant-width
/// screen-space dashes, sparser than active hidden edges, no casing).
pub fn reference_edge(p: &Painter, line: &Polyline, color: Color32) {
    trace_dashed(
        p,
        line,
        |_| true,
        (REF_DASH_LEN, REF_DASH_GAP),
        Stroke::new(REF_W, color),
    );
}

/// Draws crisp screen-space dashes (`dash_len` on, `dash_gap` off) along all
/// segments matching `include`. Because segments are already clipped to the
/// viewport, dash counts stay strictly bounded at any zoom depth.
fn trace_dashed(
    p: &Painter,
    line: &Polyline,
    include: impl Fn(f32) -> bool,
    (dash_len, dash_gap): (f32, f32),
    stroke: Stroke,
) {
    let period = dash_len + dash_gap;
    let mut phase = 0.0_f32;
    for seg in line.iter_segments() {
        if !include(seg.t_at(0.5)) {
            phase = 0.0;
            continue;
        }
        let len = seg.len();
        if len < 1e-4 {
            continue;
        }
        if seg.phase_offset != 0.0 {
            phase = seg.phase_offset.rem_euclid(period);
        }
        let dir = (seg.b - seg.a) / len;
        let mut d = 0.0_f32;
        while d < len {
            let rem = period - phase;
            if phase < dash_len {
                let draw_len = (dash_len - phase).min(len - d);
                p.line_segment([seg.a + dir * d, seg.a + dir * (d + draw_len)], stroke);
                d += draw_len;
                phase += draw_len;
            } else {
                let skip = rem.min(len - d);
                d += skip;
                phase += skip;
            }
            if phase >= period - 1e-4 {
                phase = 0.0;
            }
        }
    }
}

/// Draws the edge pill on a clipped polyline when the projected edge is long
/// enough to host it cleanly (`>= PILL_MIN_EDGE_LEN`).
pub fn pill(p: &Painter, line: &Polyline, shown: impl Fn(f32) -> bool, c: GuideColors, lit: bool) {
    if line.total_len() < PILL_MIN_EDGE_LEN {
        return;
    }
    let Some((mid, dir, t)) = line.pill_anchor() else {
        return;
    };
    draw_styled_edge_pill(p, mid, dir.normalized(), c, shown(t), lit);
}

/// Draws a box corner's L-bracket arms following each meeting edge (curved on
/// the sphere), capped at half each edge's length, with a rounded vertex cap
/// and contrast casing.
pub fn corner(p: &Painter, space: &Space, slice: &Slicer, h: &Handle, lit: bool, c: GuideColors) {
    let point = h.point(slice, 0.0);
    let Some(start) = space.screen(point) else {
        return;
    };
    if !space.clip_rect().contains(start) {
        return;
    }
    let front = h.visible(space, slice, 0.0);
    let width = if lit { ARM_LIT_W } else { ARM_W };
    let pad = if lit { HALO_PAD } else { CASING_PAD };
    let arms = |stroke: Stroke| {
        for k in 0..space.dims {
            let Some(hi) = h.sides[k] else { continue };
            let other = if hi { slice.lo[k] } else { slice.hi[k] };
            arm(p, space, point, (k, other), stroke);
        }
        p.circle_filled(start, 0.5 * stroke.width, stroke.color);
    };
    if front || lit {
        arms(Stroke::new(width + 2.0 * pad, c.backdrop(lit)));
    }
    arms(Stroke::new(width, c.stroke_color(front, lit)));
}

/// One bracket arm from corner `point` (at `start` on screen) toward `other`
/// along axis `k`, `ARM_LEN` long along the screen, never past the edge's
/// midpoint.
fn arm(p: &Painter, space: &Space, point: [f32; 3], (k, other): (usize, f32), stroke: Stroke) {
    let steps = if space.curved() { SEGMENTS / 2 } else { 1 };
    let mut prev_uvw = point;
    let mut left = ARM_LEN;
    for i in 1..=steps {
        let mut q = point;
        q[k] += (other - point[k]) * 0.5 * i as f32 / steps as f32;
        let Some(seg) = space.screen_segment(prev_uvw, q) else {
            break;
        };
        let len = seg.len();
        if len >= left && len > 1e-4 {
            p.line_segment([seg.a, seg.a + (seg.b - seg.a) * (left / len)], stroke);
            return;
        }
        p.line_segment([seg.a, seg.b], stroke);
        prev_uvw = q;
        left -= len;
    }
}
