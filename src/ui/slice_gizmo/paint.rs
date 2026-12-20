//! The gizmo drawn with zoom-invariant strokes (`strokes`) and theme-adaptive
//! monochrome instrument colors (`style`): reference domain wireframe,
//! back-facing dashed edges, front-facing solid edges with contrast casing,
//! adaptive edge pills, corner L-brackets, and the hovered/active grip painted
//! last on top in `IconTone::Accent`.

use super::guide::{Guide, Polyline};
use super::space::Space;
use super::strokes::{corner, edge_pass, pill, reference_edge};
use super::style::{GuideColors, reference_color};
use super::{Grip, active_space, handles, planes, state};
use crate::app::{OctantApp, SliceMode, Slicer};
use egui::{Color32, Painter};

/// Both Box and Planes modes have at most 12 edges.
const MAX_EDGES: usize = 12;

/// Precomputed edge entry cached once per frame on the stack.
struct CachedEdge<G> {
    guide: G,
    poly: Polyline,
    lit: bool,
}

/// Draws the slicer's reference bounds box and/or interactive guides over the
/// plot; suppressed during export. Hiding guides (`Slicer::guides`) hides only
/// the interactive slicer handles, leaving the reference bounds box controlled
/// independently by `Slicer::reference_box`.
pub fn draw(app: &OctantApp, ui: &egui::Ui, response: &egui::Response) {
    let Some(space) = active_space(app, response.rect) else {
        return;
    };
    let slice = &app.view.plot_configs.slice;
    let hovered = slice.guides.then(|| state(ui, response).hovered).flatten();
    let painter = ui.painter().with_clip_rect(response.rect);
    let visuals = ui.visuals();
    let colors = GuideColors::of(visuals);
    let ref_color = reference_color(visuals);
    if slice.mode == SliceMode::Planes {
        if slice.reference_box {
            draw_reference_box(&painter, &space, ref_color);
        }
        if !slice.guides {
            return;
        }
        let (edges, n) = planes::edges(&slice.planes);
        let grips = edges[..n].iter().map(|e| (*e, Grip::Plane(*e)));
        draw_guides(&painter, &space, slice, grips, hovered, colors);
    } else {
        if slice.reference_box && slice.is_cropped(space.dims) {
            draw_reference_box(&painter, &space, ref_color);
        }
        if !slice.guides {
            return;
        }
        let (all, n) = handles::all(space.dims);
        let grips = all[..n].iter().map(|h| (*h, Grip::Box(*h)));
        draw_guides(&painter, &space, slice, grips, hovered, colors);
    }
}

/// Draws the non-interactive full `[0..1]^dims` domain wireframe behind planes
/// or a cropped box for spatial context.
fn draw_reference_box(p: &Painter, space: &Space, color: Color32) {
    let full = Slicer {
        mode: SliceMode::Box,
        ..Slicer::default()
    };
    let (all, n) = handles::all(space.dims);
    for h in all[..n].iter().filter(|h| !h.is_corner(space.dims)) {
        reference_edge(p, &h.polyline(space, &full), color);
    }
}

/// Layered draw order: unhovered back-facing edges -> unhovered front-facing
/// edges -> unhovered pills & corners -> hovered/active grip on top.
fn draw_guides<G: Guide>(
    p: &Painter,
    space: &Space,
    slice: &Slicer,
    guides: impl Iterator<Item = (G, Grip)> + Clone,
    hovered: Option<Grip>,
    c: GuideColors,
) {
    let mut cached: [Option<CachedEdge<G>>; MAX_EDGES] = std::array::from_fn(|_| None);
    let mut count = 0;
    for (guide, grip) in guides.clone().filter(|(g, _)| !g.is_corner(space.dims)) {
        if count < MAX_EDGES {
            cached[count] = Some(CachedEdge {
                guide,
                poly: guide.polyline(space, slice),
                lit: grip.lit_by(hovered),
            });
            count += 1;
        }
    }
    let edges = &cached[..count];
    draw_idle_edges(p, space, slice, edges, c);
    draw_corners(p, space, slice, guides.clone(), hovered, false, c);
    draw_lit_edges(p, space, slice, edges, c);
    draw_corners(p, space, slice, guides, hovered, true, c);
}

/// Draws unhovered back-facing edges, then front-facing edges, then pills.
fn draw_idle_edges<G: Guide>(
    p: &Painter,
    space: &Space,
    slice: &Slicer,
    edges: &[Option<CachedEdge<G>>],
    c: GuideColors,
) {
    for front in [false, true] {
        for e in edges.iter().flatten().filter(|e| !e.lit) {
            let shown = |t| e.guide.visible(space, slice, t);
            edge_pass(p, &e.poly, shown, front, false, c);
        }
    }
    for e in edges.iter().flatten().filter(|e| !e.lit) {
        let shown = |t| e.guide.visible(space, slice, t);
        pill(p, &e.poly, shown, c, false);
    }
}

/// Draws hovered or actively dragged edges and their pills on top of idle guides.
fn draw_lit_edges<G: Guide>(
    p: &Painter,
    space: &Space,
    slice: &Slicer,
    edges: &[Option<CachedEdge<G>>],
    c: GuideColors,
) {
    for e in edges.iter().flatten().filter(|e| e.lit) {
        let shown = |t| e.guide.visible(space, slice, t);
        edge_pass(p, &e.poly, shown, false, true, c);
        edge_pass(p, &e.poly, shown, true, true, c);
    }
    for e in edges.iter().flatten().filter(|e| e.lit) {
        let shown = |t| e.guide.visible(space, slice, t);
        pill(p, &e.poly, shown, c, true);
    }
}

/// Draws either unhovered (`lit = false`) or hovered (`lit = true`) box corners.
fn draw_corners<G: Guide>(
    p: &Painter,
    space: &Space,
    slice: &Slicer,
    guides: impl Iterator<Item = (G, Grip)>,
    hovered: Option<Grip>,
    lit: bool,
    c: GuideColors,
) {
    for (_, grip) in guides.filter(|(_, grip)| grip.lit_by(hovered) == lit) {
        if let Grip::Box(h) = grip
            && h.is_corner(space.dims)
        {
            corner(p, space, slice, &h, lit, c);
        }
    }
}
