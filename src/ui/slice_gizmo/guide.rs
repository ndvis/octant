//! What box handles and plane edges share: a point at a fraction `t` along
//! them, whether the face holding it faces the camera, their clipped screen
//! polyline, and one hit test over any of them.

use super::clip::ClippedSegment;
use super::space::Space;
use crate::app::Slicer;
use egui::{Pos2, Vec2};

/// Segments a curved edge (the sphere's) is drawn and hit tested with;
/// straight ones take one.
pub const SEGMENTS: usize = 24;

/// A draggable part of the gizmo.
pub trait Guide: Copy + PartialEq {
    /// Its point at `t` (0..1) along it, in fractions.
    fn point(&self, slice: &Slicer, t: f32) -> [f32; 3];
    /// Whether a face holding its point at `t` faces the camera.
    fn visible(&self, space: &Space, slice: &Slicer, t: f32) -> bool;
    /// Whether it is a corner: a point, not an edge.
    fn is_corner(&self, _dims: usize) -> bool {
        false
    }

    /// Its clipped screen polyline: one point for a corner, one segment for a
    /// straight edge, `SEGMENTS` for a curved one.
    fn polyline(&self, space: &Space, slice: &Slicer) -> Polyline {
        if self.is_corner(space.dims) {
            return Polyline {
                segments: [None; SEGMENTS],
                count: 0,
                corner: space.screen(self.point(slice, 0.0)),
            };
        }
        let count = if space.curved() { SEGMENTS } else { 1 };
        let segments = std::array::from_fn(|i| {
            if i >= count {
                return None;
            }
            let u0 = i as f32 / count as f32;
            let u1 = (i + 1) as f32 / count as f32;
            space
                .screen_segment(self.point(slice, u0), self.point(slice, u1))
                .map(|seg| seg.in_range(u0, u1))
        });
        Polyline {
            segments,
            count,
            corner: None,
        }
    }
}

/// Clipped screen segments along a guide (or a single projected corner point).
pub struct Polyline {
    pub segments: [Option<ClippedSegment>; SEGMENTS],
    /// Segments in use (0 for a corner).
    pub count: usize,
    pub corner: Option<Pos2>,
}

impl Polyline {
    /// Iterates over the visible clipped segments in order.
    pub fn iter_segments(&self) -> impl Iterator<Item = ClippedSegment> + '_ {
        self.segments[..self.count].iter().flatten().copied()
    }

    /// Total projected screen length of all visible clipped segments.
    pub fn total_len(&self) -> f32 {
        self.iter_segments().map(ClippedSegment::len).sum()
    }

    /// Screen anchor `(pos, tangent, t)` for an edge's center pill: prefers
    /// `t = 0.5` when visible on screen, else falls back to the midpoint of
    /// the clipped visible span so zoomed-in edges keep a grabbable pill.
    pub fn pill_anchor(&self) -> Option<(Pos2, Vec2, f32)> {
        for seg in self.iter_segments() {
            let span = seg.t1 - seg.t0;
            if span > 1e-6 && seg.t0 <= 0.5 && 0.5 <= seg.t1 {
                let s = (0.5 - seg.t0) / span;
                let dir = seg.b - seg.a;
                if dir.length_sq() >= 1e-6 {
                    return Some((seg.a + dir * s, dir, 0.5));
                }
            }
        }
        let target = 0.5 * self.total_len();
        if target < 1e-3 {
            return None;
        }
        let mut acc = 0.0;
        for seg in self.iter_segments() {
            let len = seg.len();
            if acc + len >= target && len > 1e-6 {
                let s = ((target - acc) / len).clamp(0.0, 1.0);
                let dir = seg.b - seg.a;
                return Some((seg.a + dir * s, dir, seg.t_at(s)));
            }
            acc += len;
        }
        None
    }

    /// Distance from `pos` and the nearest fraction along the guide.
    fn distance(&self, pos: Pos2) -> Option<(f32, f32)> {
        if self.count == 0 {
            return self.corner.map(|p| (p.distance(pos), 0.0));
        }
        let mut best: Option<(f32, f32)> = None;
        for seg in self.iter_segments() {
            let ab = seg.b - seg.a;
            let s = ((pos - seg.a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
            let d = (seg.a + ab * s).distance(pos);
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, seg.t_at(s)));
            }
        }
        best
    }
}

/// The guide under `pos` and where along it: within `radius` points of an
/// edge, twice that of a corner (whose bracket arms reach that far);
/// corners before edges, visible guides before hidden ones.
pub fn hit<G: Guide>(
    space: &Space,
    slice: &Slicer,
    guides: &[G],
    pos: Pos2,
    radius: f32,
) -> Option<(G, f32)> {
    let mut best: Option<(f32, G, f32)> = None;
    for g in guides {
        let corner = g.is_corner(space.dims);
        let Some((d, t)) = g.polyline(space, slice).distance(pos) else {
            continue;
        };
        let (reach, bonus) = if corner {
            (2.0 * radius, radius)
        } else {
            (radius, 0.0)
        };
        let hidden = if g.visible(space, slice, t) {
            0.0
        } else {
            0.5 * radius
        };
        let score = d - bonus + hidden;
        if d <= reach && best.is_none_or(|(s, ..)| score < s) {
            best = Some((score, *g, t));
        }
    }
    best.map(|(_, g, t)| (g, t))
}
