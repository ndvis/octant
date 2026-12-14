//! 3D camera near-plane clipping and 2D viewport clipping for slicer guide
//! segments. Keeping projected endpoints bounded to the canvas guarantees
//! constant screen-space stroke width, prevents disappearing edges at close
//! zoom, and bounds dashed-line work per frame.

use egui::{Pos2, Rect};

/// Margin (points) past the canvas edges kept during 2D clipping so stroke
/// halos, caps and corner brackets near the border never clip prematurely.
pub const CLIP_MARGIN: f32 = 16.0;

/// A screen-space segment clipped to the camera near plane and viewport, with
/// the fractional parameter range `[t0, t1]` along the source segment and the
/// screen-space `phase_offset` from its unclipped anchor to `a`.
#[derive(Clone, Copy, Debug)]
pub struct ClippedSegment {
    pub a: Pos2,
    pub b: Pos2,
    pub t0: f32,
    pub t1: f32,
    pub phase_offset: f32,
}

impl ClippedSegment {
    /// Remaps `[t0, t1]` from a sub-segment `[u0, u1]` into the full guide's
    /// parameter range.
    pub fn in_range(self, u0: f32, u1: f32) -> Self {
        let span = u1 - u0;
        Self {
            t0: u0 + span * self.t0,
            t1: u0 + span * self.t1,
            ..self
        }
    }

    /// Fraction along the guide at `s` (0..1) between `self.a` and `self.b`.
    pub fn t_at(self, s: f32) -> f32 {
        self.t0 + (self.t1 - self.t0) * s
    }

    /// Screen length of this clipped segment.
    pub fn len(self) -> f32 {
        self.a.distance(self.b)
    }
}

/// Clips a view-space segment `(va, vb)` (camera looking down `-z`) against
/// the near plane `dist >= near * 1.001`. Returns clipped view endpoints and
/// their `[t0, t1]` fractions along `(va, vb)`.
pub fn clip_view_segment(
    va: [f32; 3],
    vb: [f32; 3],
    near: f32,
) -> Option<([f32; 3], [f32; 3], f32, f32)> {
    let limit = near * 1.001;
    let da = -va[2] - limit;
    let db = -vb[2] - limit;
    if da < 0.0 && db < 0.0 {
        return None;
    }
    let lerp = |t: f32| {
        [
            va[0] + (vb[0] - va[0]) * t,
            va[1] + (vb[1] - va[1]) * t,
            va[2] + (vb[2] - va[2]) * t,
        ]
    };
    if da < 0.0 {
        let t0 = (-da / (db - da)).clamp(0.0, 1.0);
        return Some((lerp(t0), vb, t0, 1.0));
    }
    if db < 0.0 {
        let t1 = (da / (da - db)).clamp(0.0, 1.0);
        return Some((va, lerp(t1), 0.0, t1));
    }
    Some((va, vb, 0.0, 1.0))
}

/// Liang–Barsky 2D segment clipping against `rect`. Returns clipped screen
/// points and their `[u0, u1]` fractions along `(a, b)`.
pub fn clip_rect_segment(a: Pos2, b: Pos2, rect: Rect) -> Option<(Pos2, Pos2, f32, f32)> {
    let d = b - a;
    if d.length_sq() < 1e-12 {
        return rect.contains(a).then_some((a, b, 0.0, 1.0));
    }
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;
    let checks = [
        (-d.x, a.x - rect.min.x),
        (d.x, rect.max.x - a.x),
        (-d.y, a.y - rect.min.y),
        (d.y, rect.max.y - a.y),
    ];
    for (p, q) in checks {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
            if t0 > t1 {
                return None;
            }
        }
    }
    Some((a + d * t0, a + d * t1, t0, t1))
}
