//! Hover picking and card rendering for scattered 3D point clouds (`PlotType::Points`).

use egui::{Pos2, Rect};

use crate::app::layers::points_state::PointsState;
use crate::app::{OctantApp, PointsPlotConfig};
use crate::ui::hover::Camera3D;
use crate::ui::hover::card::{self, Anchoring, HoverCard, HoverValue};
use crate::ui::hover::points_fields::point_fields;
use crate::utils::colormap::evaluate_color_cpu;

/// Logical pixels around a point's centre that count as on it, however small it is drawn.
const PICK_RADIUS_PX: f32 = 4.0;

struct PickHit {
    /// The batch id and the point's index in it.
    key: (u64, usize),
    screen_pos: Pos2,
    world_xyz: [f64; 3],
    color_val: f32,
    size_val: Option<f32>,
}

/// Renders the hover card of the drawn point under `hover_pos` (picked on the GPU), with
/// the attributes the source read of it (`sync_points_pipeline` asks once per point).
pub fn show_points_hover(
    app: &OctantApp,
    ctx: &egui::Context,
    _ui: &mut egui::Ui,
    rect: Rect,
    hover_pos: Pos2,
) {
    let Some(state) = app.layers.base.data.scattered.as_ref() else {
        return;
    };
    let camera = Camera3D::from_app(app, rect);
    let Some(hit) = picked_point(app, state, &camera, (ctx, rect, hover_pos)) else {
        return;
    };
    let details = (state.hover.as_ref())
        .filter(|(key, _)| *key == hit.key)
        .and_then(|(_, d)| d.as_deref());
    let color_var = state
        .color_var()
        .unwrap_or(PointsPlotConfig::DEFAULT_COLOR_BY);
    let (swatch, value) = headline(app, color_var, hit.color_val);
    let units = app
        .effective_dataset_metadata()
        .and_then(|m| m.variables.iter().find(|v| v.name == color_var))
        .and_then(|v| v.units.as_deref())
        .unwrap_or("");
    let size_var = state.loaded.as_ref().and_then(|l| l.fields.size.as_deref());
    let size = size_var.zip(hit.size_val);
    let fields = point_fields(hit.world_xyz, size, details);
    let class_name = details
        .filter(|_| color_var == "Classification")
        .and_then(|d| d.classification.as_ref()?.1.as_deref());
    let card = HoverCard {
        title: HoverCard::title_for(color_var, None),
        value,
        units: class_name.unwrap_or(units),
        swatch,
        layers: &[],
        fields: &fields,
    };
    card::show_card(
        ctx,
        rect,
        hover_pos,
        Some(hit.screen_pos),
        Anchoring::Connected,
        &card,
    );
}

/// The point's swatch and headline value: its own colour when coloured directly by RGB,
/// else the colormap's colour of `value`.
fn headline(app: &OctantApp, var: &str, value: f32) -> (egui::Color32, HoverValue) {
    if app.is_points_direct_color(&app.layers.base) {
        return direct_color(var, value);
    }
    let swatch = evaluate_color_cpu(value, &app.get_color_params(&app.layers.base));
    (swatch, HoverValue::from_raw(value, None))
}

/// The drawn colour and headline of a point coloured directly by its RGB (packed RGBA bits,
/// `points.wgsl`): the band combination for `RGB`/`RGBA`, the channel's 8-bit value for one band.
fn direct_color(var: &str, packed: f32) -> (egui::Color32, HoverValue) {
    let [r, g, b, a] = packed.to_bits().to_le_bytes();
    let color = egui::Color32::from_rgba_unmultiplied(r, g, b, a);
    let value = match var {
        "Red" => HoverValue::Scalar(f32::from(r)),
        "Green" => HoverValue::Scalar(f32::from(g)),
        "Blue" => HoverValue::Scalar(f32::from(b)),
        _ => HoverValue::Composite(crate::ui::hover::composite::CompositeKind::TrueColor),
    };
    (color, value)
}

/// Asks the GPU for the drawn point under `hover_pos` and reads the last answer (a frame or
/// two behind; repaints until it catches up with the cursor).
fn picked_point(
    app: &OctantApp,
    state: &PointsState,
    camera: &Camera3D,
    (ctx, rect, hover_pos): (&egui::Context, Rect, Pos2),
) -> Option<PickHit> {
    let renderer = app.layers.base.renderers.points.as_ref()?;
    let ppp = ctx.pixels_per_point();
    let cursor_px = [
        (hover_pos.x - rect.min.x) * ppp,
        (hover_pos.y - rect.min.y) * ppp,
    ];
    renderer.request_pick(cursor_px, PICK_RADIUS_PX * ppp);
    let pick = renderer.picked();
    let pending = renderer.pick_pending(camera.orbit.uniform());
    if pending || pick.is_none_or(|p| p.cursor_px != cursor_px) {
        ctx.request_repaint();
    }
    let (batch_id, point) = pick?.hit?;
    let batch = state.batches.iter().find(|b| b.id == batch_id)?;
    let local_idx = usize::try_from(point).ok()?;
    let start = local_idx.checked_mul(3)?;
    let rel = batch.positions.get(start..start.checked_add(3)?)?;
    let world_xyz = [0, 1, 2].map(|i| batch.origin[i] + f64::from(rel[i]));
    let scene = state.scene(app.view.plot_configs.points.vertical_exaggeration);
    let screen_pos = camera.project_point(scene.to_scene(world_xyz))?;
    Some(PickHit {
        key: (batch_id, local_idx),
        screen_pos,
        world_xyz,
        color_val: batch.color.get(local_idx).copied().unwrap_or(f32::NAN),
        size_val: batch.size.as_ref().and_then(|s| s.get(local_idx).copied()),
    })
}
