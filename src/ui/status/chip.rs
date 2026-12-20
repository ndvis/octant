//! The floating chip under the top-right end of the hairline: the progress
//! label and, while Stop can cancel the load, the Stop button, in one box
//! in the corner, or left of the compass when they would overlap. Shown for
//! slow loads, while the pointer is over the line or the chip, and while
//! keyboard focus is in the top bar (its Stop button is one of the bar's
//! stops, `chip_stop`).

use super::{LabelBuf, Loading};
use crate::app::OctantApp;
use crate::i18n::{CommonKey, fill, tr};
use crate::ui::icons::{Icon, IconSize, ToolbarButton};
use crate::ui::keyboard::regions::{self, Region};
use egui::{Align2, Area, Context, Frame, Id, LayerId, Order, Pos2, Rect, Response, Vec2, vec2};

/// Height of the strip over the line that shows the chip on hover.
const HOVER_HEIGHT: f32 = 8.0;
/// Space between the chip and the canvas's right edge.
const EDGE_GAP: f32 = 8.0;
/// Space between the chip and a compass dial it steps left of.
const DIAL_GAP: f32 = 16.0;
/// Opacity of the chip's fill: the plot shows through.
const FILL_ALPHA: f32 = 0.5;

fn area_id() -> Id {
    Id::unique("loading_chip")
}

/// Where the Stop button's id is kept between frames.
fn stop_key() -> Id {
    Id::unique("loading_chip_stop")
}

/// Where the chip's rect is kept while it is shown (its hover target).
fn rect_key() -> Id {
    Id::unique("loading_chip_rect")
}

/// The chip is not drawn this frame.
pub(super) fn hide(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<Rect>(rect_key()));
    forget_stop(ctx);
}

/// The Stop button is not drawn this frame: forget it, and give the top bar
/// the focus it held (Enter on Stop ends the load, and with it the button).
fn forget_stop(ctx: &Context) {
    let stop = ctx.data_mut(|d| {
        let stop = d.get_temp::<Id>(stop_key());
        d.remove::<Id>(stop_key());
        stop
    });
    if stop.is_some() && ctx.memory(|m| m.focused()) == stop {
        regions::enter(ctx, Region::TopBar);
    }
}

/// The Stop button as drawn last frame, for the top bar's arrow keys.
pub fn chip_stop(ctx: &Context) -> Option<Response> {
    let id = ctx.data(|d| d.get_temp::<Id>(stop_key()))?;
    ctx.read_response(id)
}

/// Draws the chip when `slow`, hovered, or the top bar holds focus (which
/// includes the chip's own Stop button).
pub(super) fn show_chip(
    app: &mut OctantApp,
    ctx: &Context,
    canvas: Rect,
    loading: Loading,
    slow: bool,
) {
    // Stop is in reach of the bar's arrow keys only while the bar shows,
    // not from its hidden strip.
    let focused = loading.cancellable
        && app.ui.layout.show_top_bar
        && regions::holds_focus(ctx, Region::TopBar);
    if !(slow || hovered(ctx, canvas) || focused) {
        return hide(ctx);
    }
    // Flush under the line, no gap.
    let top = canvas.top() + super::hairline::HEIGHT;
    let size = ctx.memory(|m| m.area_rect(area_id())).map(|r| r.size());
    let dial = crate::ui::compass::shown_dial(app, canvas);
    let at = Pos2::new(right_edge(canvas, top, size, dial), top);
    let chip = boxed(ctx, area_id(), at, canvas, |ui| {
        ui.horizontal(|ui| {
            label(ui, loading);
            loading.cancellable.then(|| stop_button(app, ui))
        })
        .inner
    });
    ctx.data_mut(|d| d.insert_temp(rect_key(), chip.response.rect));
    let Some(stop) = chip.inner else {
        return forget_stop(ctx);
    };
    ctx.data_mut(|d| d.insert_temp(stop_key(), stop.id));
    // Focus on the Stop button counts as focus in the top bar; the bar or
    // its strip stays the region's entry.
    regions::register_part(
        ctx,
        Region::TopBar,
        chip.response.layer_id,
        chip.response.rect,
    );
}

/// Whether the pointer is over the line's hover strip (on the canvas, not
/// a panel covering it) or over the chip shown last frame (not covered by
/// a foreground panel or modal).
fn hovered(ctx: &Context, canvas: Rect) -> bool {
    let strip = Rect::from_min_size(canvas.left_top(), vec2(canvas.width(), HOVER_HEIGHT));
    let last_chip = ctx.data(|d| d.get_temp::<Rect>(rect_key()));
    let chip_layer = LayerId::new(Order::Middle, area_id());
    ctx.pointer_hover_pos().is_some_and(|p| {
        let top = ctx.layer_id_at(p);
        let on_canvas = top.is_some_and(|l| l.order == Order::Background);
        let on_chip = top == Some(chip_layer);
        (on_canvas && strip.contains(p)) || (on_chip && last_chip.is_some_and(|r| r.contains(p)))
    })
}

/// The chip's right edge: [`EDGE_GAP`] in from the canvas's right edge,
/// or [`DIAL_GAP`] left of the compass `dial` when a chip of `size` (as
/// drawn last frame) at `top` there would overlap it (the box is kept
/// within `canvas` by `boxed`).
pub(super) fn right_edge(canvas: Rect, top: f32, size: Option<Vec2>, dial: Option<Rect>) -> f32 {
    let corner = canvas.right() - EDGE_GAP;
    let (Some(size), Some(dial)) = (size, dial) else {
        return corner;
    };
    let chip = Rect::from_min_size(Pos2::new(corner - size.x, top), size);
    match chip.intersects(dial) {
        true => dial.left() - DIAL_GAP,
        false => corner,
    }
}

/// A translucent box (the popup's theme border, no shadow) with its
/// top-right corner at `at`, constrained to `canvas`.
fn boxed<R>(
    ctx: &Context,
    id: Id,
    at: Pos2,
    canvas: Rect,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    Area::new(id)
        .order(Order::Middle)
        .pivot(Align2::RIGHT_TOP)
        .fixed_pos(at)
        .constrain_to(canvas)
        .show(ctx, |ui| {
            let fill = ui.visuals().extreme_bg_color.gamma_multiply(FILL_ALPHA);
            Frame::popup(ui.style())
                .fill(fill)
                .shadow(egui::Shadow::NONE)
                .show(ui, add)
                .inner
        })
}

/// The label, at a fixed width so changing figures never move the chip,
/// as tall as the Stop button so the chip keeps its height without it.
fn label(ui: &mut egui::Ui, loading: Loading) {
    let mut buf: LabelBuf = [0; 160];
    let width = label_width(ui);
    let size = vec2(width, ToolbarButton::side(IconSize::Md));
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_min_width(width);
        ui.label(rich(loading.label(&mut buf)));
    });
}

/// The Stop button; its response.
fn stop_button(app: &mut OctantApp, ui: &mut egui::Ui) -> Response {
    let stop = ui.add(ToolbarButton::new(Icon::Stop, tr(CommonKey::Abort)).compact(true));
    // The button outlives what it can stop by up to `GRACE`: stop only
    // what still runs.
    if stop.clicked() && Loading::from_app(app).is_some_and(|l| l.cancellable) {
        app.abort_current_fetch();
    }
    stop
}

fn rich(text: &str) -> egui::RichText {
    egui::RichText::new(text).strong()
}

/// Width of the widest label: "Loading..." or a figure with wide digits.
/// Measured every frame: egui's galley cache makes it a lookup, and it
/// follows font changes (CJK fonts arrive after a language switch on the web).
fn label_width(ui: &egui::Ui) -> f32 {
    let mut buf: LabelBuf = [0; 160];
    let widest = fill(
        &mut buf,
        tr(CommonKey::FetchingProgress),
        // `ByteSize` rounds to one decimal: just under a GB reads 1024.0 MB.
        &[&"1024.0 MB", &"100"],
    );
    let width = |text: &str| {
        egui::WidgetText::from(rich(text))
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            )
            .size()
            .x
    };
    width(widest).max(width(tr(CommonKey::Loading)))
}
