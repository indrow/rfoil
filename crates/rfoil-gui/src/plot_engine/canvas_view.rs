//! Interactive GPU-accelerated `PlotView` rendered with `gpui::canvas` and `PathBuilder`.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    canvas, div, point, px, quad, size, App, Bounds, ContentMask, Context, ElementId, Entity, Font,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement as _, PathBuilder, Pixels, Point, Render, ScrollDelta, ScrollEvent, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TextAlign, TextRun, Window,
};
use gpui_component::ActiveTheme as _;

use crate::plot_engine::primitives::{LegendCorner, MarkerShape, PlotModel, RefAxis, StrokeStyle};
use crate::plot_engine::viewport::{
    compute_auto_bounds, format_tick, nice_ticks, AxisRange, AxisSyncEvent, LinkedAxis, PlotViewport,
};
use crate::theme::{self, AeroPalette};

const MARGIN_TOP: f32 = 16.0;
const MARGIN_RIGHT: f32 = 16.0;
const MARGIN_BOTTOM_WITH_TICKS: f32 = 42.0;
const MARGIN_BOTTOM_COMPACT: f32 = 12.0;
const MARGIN_LEFT_WITH_TICKS: f32 = 62.0;
const MARGIN_LEFT_COMPACT: f32 = 16.0;

/// An interactive scientific 2D plot view backed by GPUI's vector path renderer.
pub struct PlotView {
    id: ElementId,
    debug_id: &'static str,
    model: PlotModel,
    viewport: PlotViewport,
    x_link: Option<Entity<LinkedAxis>>,
    y_link: Option<Entity<LinkedAxis>>,
    _subscriptions: Vec<Subscription>,
    hover_pos: Option<Point<Pixels>>,
    hover_data: Option<(f64, f64)>,
    drag_origin: Option<(Point<Pixels>, AxisRange, AxisRange)>,
    last_plot_rect: Rc<Cell<Bounds<Pixels>>>,
}

impl PlotView {
    pub fn new(
        id: impl Into<ElementId>,
        debug_id: &'static str,
        x_link: Option<Entity<LinkedAxis>>,
        y_link: Option<Entity<LinkedAxis>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = Vec::new();
        if let Some(link) = &x_link {
            subscriptions.push(cx.subscribe(link, |this, _, event: &AxisSyncEvent, cx| {
                if event.source_id == cx.entity_id() {
                    return;
                }
                match event.range {
                    Some(range) => {
                        this.viewport.x = range;
                        this.viewport.auto_x = false;
                    }
                    None => {
                        this.viewport.auto_x = true;
                        let (auto_x, _) = compute_auto_bounds(&this.model);
                        this.viewport.x = auto_x;
                    }
                }
                cx.notify();
            }));
        }
        if let Some(link) = &y_link {
            subscriptions.push(cx.subscribe(link, |this, _, event: &AxisSyncEvent, cx| {
                if event.source_id == cx.entity_id() {
                    return;
                }
                match event.range {
                    Some(range) => {
                        this.viewport.y = range;
                        this.viewport.auto_y = false;
                    }
                    None => {
                        this.viewport.auto_y = true;
                        let (_, auto_y) = compute_auto_bounds(&this.model);
                        this.viewport.y = auto_y;
                    }
                }
                cx.notify();
            }));
        }

        Self {
            id: id.into(),
            debug_id,
            model: PlotModel::default(),
            viewport: PlotViewport::default(),
            x_link,
            y_link,
            _subscriptions: subscriptions,
            hover_pos: None,
            hover_data: None,
            drag_origin: None,
            last_plot_rect: Rc::new(Cell::new(Bounds::default())),
        }
    }

    pub fn set_y_center_hint(&mut self, center: Option<f64>) {
        self.viewport.y_center_hint = center;
    }

    pub fn set_model(&mut self, model: PlotModel, cx: &mut Context<Self>) {
        self.viewport.invert_y = model.invert_y;
        self.viewport.aspect_locked = model.aspect_locked;
        let (auto_x, auto_y) = compute_auto_bounds(&model);
        if self.viewport.auto_x {
            self.viewport.x = auto_x;
        }
        if self.viewport.auto_y {
            self.viewport.y = auto_y;
        }
        self.model = model;
        cx.notify();
    }

    pub fn model(&self) -> &PlotModel {
        &self.model
    }

    pub fn viewport(&self) -> &PlotViewport {
        &self.viewport
    }

    pub fn hover_data(&self) -> Option<(f64, f64)> {
        self.hover_data
    }

    pub fn effective_y_range(&self) -> AxisRange {
        let rect = self.last_plot_rect.get();
        self.viewport.effective_y_range(rect.size.width.as_f32(), rect.size.height.as_f32())
    }

    pub fn reset_view(&mut self, cx: &mut Context<Self>) {
        let (auto_x, auto_y) = compute_auto_bounds(&self.model);
        self.viewport.x = auto_x;
        self.viewport.y = auto_y;
        self.viewport.auto_x = true;
        self.viewport.auto_y = true;
        self.emit_x_link(None, cx);
        self.emit_y_link(None, cx);
        cx.notify();
    }

    /// Zooms the viewport around normalized plot coordinates `(u, v)` in `0..=1`.
    pub fn zoom_at(&mut self, factor: f64, anchor_norm: (f64, f64), cx: &mut Context<Self>) {
        let u = anchor_norm.0.clamp(0.0, 1.0);
        let v = anchor_norm.1.clamp(0.0, 1.0);
        let x_anchor = self.viewport.x.min + u * self.viewport.x.span();
        self.viewport.x = self.viewport.x.zoom_around(x_anchor, factor);
        self.viewport.auto_x = false;

        if !self.viewport.aspect_locked {
            let v_data = if self.viewport.invert_y { v } else { 1.0 - v };
            let y_anchor = self.viewport.y.min + v_data * self.viewport.y.span();
            self.viewport.y = self.viewport.y.zoom_around(y_anchor, factor);
            self.viewport.auto_y = false;
            self.emit_y_link(Some(self.viewport.y), cx);
        }
        self.emit_x_link(Some(self.viewport.x), cx);
        cx.notify();
    }

    /// Shifts the viewport in data units.
    pub fn pan_by_data(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        self.viewport.x = self.viewport.x.pan(dx);
        self.viewport.auto_x = false;
        self.emit_x_link(Some(self.viewport.x), cx);

        if !self.viewport.aspect_locked {
            self.viewport.y = self.viewport.y.pan(dy);
            self.viewport.auto_y = false;
            self.emit_y_link(Some(self.viewport.y), cx);
        } else if let Some(center) = self.viewport.y_center_hint.as_mut() {
            *center += dy;
        }
        cx.notify();
    }

    fn emit_x_link(&self, range: Option<AxisRange>, cx: &mut Context<Self>) {
        if let Some(link) = &self.x_link {
            let source_id = cx.entity_id();
            link.update(cx, |state, cx| {
                state.range = range;
                cx.emit(AxisSyncEvent { range, source_id });
            });
        }
    }

    fn emit_y_link(&self, range: Option<AxisRange>, cx: &mut Context<Self>) {
        if let Some(link) = &self.y_link {
            let source_id = cx.entity_id();
            link.update(cx, |state, cx| {
                state.range = range;
                cx.emit(AxisSyncEvent { range, source_id });
            });
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let rect = self.last_plot_rect.get();
        let w = rect.size.width.as_f32();
        let h = rect.size.height.as_f32();
        if w <= 1.0 || h <= 1.0 {
            return;
        }
        let dy = match event.delta {
            ScrollDelta::Lines(delta) => delta.y,
            ScrollDelta::Pixels(delta) => delta.y.as_f32() / 24.0,
        };
        if dy.abs() < 1.0e-4 {
            return;
        }
        let factor = if dy > 0.0 { 0.85 } else { 1.0 / 0.85 };
        let u = ((event.position.x - rect.origin.x).as_f32() / w) as f64;
        let v = ((event.position.y - rect.origin.y).as_f32() / h) as f64;
        self.zoom_at(factor, (u, v), cx);
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if event.click_count >= 2 {
            self.drag_origin = None;
            self.reset_view(cx);
            return;
        }
        let y_range = self.effective_y_range();
        self.drag_origin = Some((event.position, self.viewport.x, y_range));
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let rect = self.last_plot_rect.get();
        let w = rect.size.width.as_f32();
        let h = rect.size.height.as_f32();
        if w <= 1.0 || h <= 1.0 {
            return;
        }

        if let Some((origin, start_x, start_y)) = self.drag_origin {
            if event.dragging() {
                let dx_px = (event.position.x - origin.x).as_f32() as f64;
                let dy_px = (event.position.y - origin.y).as_f32() as f64;
                let dx_data = -dx_px / w as f64 * start_x.span();
                let dy_sign = if self.viewport.invert_y { -1.0 } else { 1.0 };
                let dy_data = dy_sign * dy_px / h as f64 * start_y.span();

                self.viewport.x = start_x.pan(dx_data);
                self.viewport.auto_x = false;
                self.emit_x_link(Some(self.viewport.x), cx);

                if !self.viewport.aspect_locked {
                    self.viewport.y = start_y.pan(dy_data);
                    self.viewport.auto_y = false;
                    self.emit_y_link(Some(self.viewport.y), cx);
                } else {
                    self.viewport.y_center_hint = Some(start_y.center() + dy_data);
                }
                cx.notify();
                return;
            }
            self.drag_origin = None;
        }

        if rect.contains(&event.position) {
            self.hover_pos = Some(event.position);
            self.hover_data = Some(self.viewport.pixel_to_data(event.position, rect));
            cx.notify();
        } else if self.hover_pos.is_some() {
            self.hover_pos = None;
            self.hover_data = None;
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, _event: &MouseUpEvent, _window: &mut Window, _cx: &mut Context<Self>) {
        self.drag_origin = None;
    }

    fn on_hover(&mut self, hovered: &bool, _window: &mut Window, cx: &mut Context<Self>) {
        if !*hovered && (self.hover_pos.is_some() || self.drag_origin.is_some()) {
            self.hover_pos = None;
            self.hover_data = None;
            self.drag_origin = None;
            cx.notify();
        }
    }
}

impl Render for PlotView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let model = self.model.clone();
        let viewport = self.viewport.clone();
        let hover_pos = self.hover_pos;
        let hover_data = self.hover_data;
        let rect_cell = self.last_plot_rect.clone();
        let mono_font = cx.theme().mono_font_family.clone();
        let ui_font = cx.theme().font_family.clone();
        let left_margin = if model.show_y_ticks { MARGIN_LEFT_WITH_TICKS } else { MARGIN_LEFT_COMPACT };
        let bottom_margin = if model.show_x_ticks { MARGIN_BOTTOM_WITH_TICKS } else { MARGIN_BOTTOM_COMPACT };

        div()
            .id(self.id.clone())
            .debug_selector({
                let debug_id = self.debug_id;
                move || debug_id.into()
            })
            .size_full()
            .bg(palette.surface)
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_hover(cx.listener(Self::on_hover))
            .child(
                canvas(
                    move |bounds, _, _| {
                        let plot_rect = compute_plot_rect(bounds, left_margin, bottom_margin);
                        rect_cell.set(plot_rect);
                        plot_rect
                    },
                    move |bounds, plot_rect, window, cx| {
                        if bounds.size.width.as_f32() < 24.0 || bounds.size.height.as_f32() < 24.0 {
                            return;
                        }
                        let mut text_font = window.text_style().font();
                        text_font.family = ui_font;
                        let mut tick_font = text_font.clone();
                        tick_font.family = mono_font;

                        paint_plot(
                            plot_rect, &model, &viewport, hover_pos, hover_data, &palette, &text_font, &tick_font,
                            window, cx,
                        );
                    },
                )
                .size_full(),
            )
    }
}

fn compute_plot_rect(bounds: Bounds<Pixels>, left_margin: f32, bottom_margin: f32) -> Bounds<Pixels> {
    let width = (bounds.size.width.as_f32() - left_margin - MARGIN_RIGHT).max(1.0);
    let height = (bounds.size.height.as_f32() - MARGIN_TOP - bottom_margin).max(1.0);
    Bounds {
        origin: point(bounds.origin.x + px(left_margin), bounds.origin.y + px(MARGIN_TOP)),
        size: size(px(width), px(height)),
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_plot(
    plot_rect: Bounds<Pixels>,
    model: &PlotModel,
    viewport: &PlotViewport,
    hover_pos: Option<Point<Pixels>>,
    hover_data: Option<(f64, f64)>,
    palette: &AeroPalette,
    ui_font: &Font,
    mono_font: &Font,
    window: &mut Window,
    cx: &mut App,
) {
    let w = plot_rect.size.width.as_f32();
    let h = plot_rect.size.height.as_f32();
    let y_range = viewport.effective_y_range(w, h);

    // Surface frame
    window.paint_quad(quad(plot_rect, px(2.0), palette.surface, px(1.0), palette.border, Default::default()));

    let x_target = ((w / 90.0).floor() as usize).clamp(3, 10);
    let y_target = ((h / 52.0).floor() as usize).clamp(3, 8);
    let (x_ticks, x_step) = nice_ticks(viewport.x.min, viewport.x.max, x_target);
    let (y_ticks, y_step) = nice_ticks(y_range.min, y_range.max, y_target);

    // Grid lines
    if model.show_grid {
        let mut grid_builder = PathBuilder::stroke(px(1.0));
        for &tx in &x_ticks {
            let p = viewport.data_to_pixel(tx, y_range.min, plot_rect);
            if p.x > plot_rect.left() + px(1.0) && p.x < plot_rect.right() - px(1.0) {
                grid_builder.move_to(point(p.x, plot_rect.top()));
                grid_builder.line_to(point(p.x, plot_rect.bottom()));
            }
        }
        for &ty in &y_ticks {
            let p = viewport.data_to_pixel(viewport.x.min, ty, plot_rect);
            if p.y > plot_rect.top() + px(1.0) && p.y < plot_rect.bottom() - px(1.0) {
                grid_builder.move_to(point(plot_rect.left(), p.y));
                grid_builder.line_to(point(plot_rect.right(), p.y));
            }
        }
        if let Ok(path) = grid_builder.build() {
            window.paint_path(path, palette.grid);
        }
    }

    // Tick marks and labels
    let tick_size = px(10.5);
    if model.show_x_ticks {
        for &tx in &x_ticks {
            let p = viewport.data_to_pixel(tx, y_range.min, plot_rect);
            if p.x < plot_rect.left() - px(1.0) || p.x > plot_rect.right() + px(1.0) {
                continue;
            }
            let mut b = PathBuilder::stroke(px(1.0));
            b.move_to(point(p.x, plot_rect.bottom()));
            b.line_to(point(p.x, plot_rect.bottom() + px(4.0)));
            if let Ok(path) = b.build() {
                window.paint_path(path, palette.border);
            }
            let label = format_tick(tx, x_step);
            draw_label(
                &label,
                point(p.x - px(32.0), plot_rect.bottom() + px(6.0)),
                px(64.0),
                TextAlign::Center,
                tick_size,
                mono_font,
                palette.muted,
                window,
                cx,
            );
        }
    }

    if model.show_y_ticks {
        for &ty in &y_ticks {
            let p = viewport.data_to_pixel(viewport.x.min, ty, plot_rect);
            if p.y < plot_rect.top() - px(1.0) || p.y > plot_rect.bottom() + px(1.0) {
                continue;
            }
            let mut b = PathBuilder::stroke(px(1.0));
            b.move_to(point(plot_rect.left() - px(4.0), p.y));
            b.line_to(point(plot_rect.left(), p.y));
            if let Ok(path) = b.build() {
                window.paint_path(path, palette.border);
            }
            let label = format_tick(ty, y_step);
            draw_label(
                &label,
                point(plot_rect.left() - px(58.0), p.y - px(7.0)),
                px(52.0),
                TextAlign::Right,
                tick_size,
                mono_font,
                palette.muted,
                window,
                cx,
            );
        }
    }

    // Axis titles
    if !model.x_label.is_empty() && model.show_x_ticks {
        draw_label(
            model.x_label.as_ref(),
            point(plot_rect.left(), plot_rect.bottom() + px(22.0)),
            plot_rect.size.width,
            TextAlign::Center,
            px(11.0),
            ui_font,
            palette.muted,
            window,
            cx,
        );
    }
    if !model.y_label.is_empty() {
        draw_label(
            model.y_label.as_ref(),
            point(plot_rect.left() + px(6.0), plot_rect.top() + px(4.0)),
            px(120.0),
            TextAlign::Left,
            px(11.0),
            ui_font,
            palette.muted,
            window,
            cx,
        );
    }

    // Clipped plot interior: reference lines, series curves, markers, crosshair
    window.with_content_mask(Some(ContentMask { bounds: plot_rect }), |window| {
        for rline in &model.reference_lines {
            let mut b = PathBuilder::stroke(px(1.0));
            if rline.dashed {
                b = b.dash_array(&[px(5.0), px(4.0)]);
            }
            match rline.axis {
                RefAxis::Horizontal => {
                    let p = viewport.data_to_pixel(viewport.x.min, rline.value, plot_rect);
                    b.move_to(point(plot_rect.left(), p.y));
                    b.line_to(point(plot_rect.right(), p.y));
                }
                RefAxis::Vertical => {
                    let p = viewport.data_to_pixel(rline.value, y_range.min, plot_rect);
                    b.move_to(point(p.x, plot_rect.top()));
                    b.line_to(point(p.x, plot_rect.bottom()));
                }
            }
            if let Ok(path) = b.build() {
                window.paint_path(path, rline.color);
            }
            if let Some(label) = &rline.label {
                let p = match rline.axis {
                    RefAxis::Horizontal => {
                        let y = viewport.data_to_pixel(viewport.x.min, rline.value, plot_rect).y;
                        point(plot_rect.left() + px(8.0), y - px(14.0))
                    }
                    RefAxis::Vertical => {
                        let x = viewport.data_to_pixel(rline.value, y_range.min, plot_rect).x;
                        point(x + px(4.0), plot_rect.top() + px(6.0))
                    }
                };
                draw_label(label.as_ref(), p, px(80.0), TextAlign::Left, px(9.5), mono_font, rline.color, window, cx);
            }
        }

        for series in &model.series {
            if series.line_width > 0.0 {
                let mut builder = PathBuilder::stroke(px(series.line_width));
                if series.stroke == StrokeStyle::Dashed {
                    builder = builder.dash_array(&[px(6.0), px(4.0)]);
                }
                let mut in_segment = false;
                let mut any_segment = false;
                for (&x, &y) in series.x.iter().zip(&series.y) {
                    if x.is_finite() && y.is_finite() {
                        let p = viewport.data_to_pixel(x, y, plot_rect);
                        if in_segment {
                            builder.line_to(p);
                            any_segment = true;
                        } else {
                            builder.move_to(p);
                            in_segment = true;
                        }
                    } else {
                        in_segment = false;
                    }
                }
                if any_segment {
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, series.color);
                    }
                }
            }

            match series.marker {
                MarkerShape::None => {}
                MarkerShape::FilledCircle(radius) => {
                    for (&x, &y) in series.x.iter().zip(&series.y) {
                        if x.is_finite() && y.is_finite() {
                            let c = viewport.data_to_pixel(x, y, plot_rect);
                            paint_circle(c, px(radius), series.color, true, px(1.0), window);
                        }
                    }
                }
                MarkerShape::OpenRing(radius) => {
                    for (&x, &y) in series.x.iter().zip(&series.y) {
                        if x.is_finite() && y.is_finite() {
                            let c = viewport.data_to_pixel(x, y, plot_rect);
                            paint_circle(c, px(radius), series.color, false, px(1.6), window);
                        }
                    }
                }
            }
        }

        // Hover crosshair
        if let Some(pos) = hover_pos {
            let mut b = PathBuilder::stroke(px(1.0)).dash_array(&[px(3.0), px(3.0)]);
            b.move_to(point(pos.x, plot_rect.top()));
            b.line_to(point(pos.x, plot_rect.bottom()));
            b.move_to(point(plot_rect.left(), pos.y));
            b.line_to(point(plot_rect.right(), pos.y));
            if let Ok(path) = b.build() {
                window.paint_path(path, palette.crosshair);
            }
        }
    });

    // Empty hint centered inside the plot frame
    if let Some(hint) = &model.empty_hint {
        draw_label(
            hint.as_ref(),
            point(plot_rect.left(), plot_rect.center().y - px(8.0)),
            plot_rect.size.width,
            TextAlign::Center,
            px(12.0),
            ui_font,
            palette.muted,
            window,
            cx,
        );
    }

    // Optional top-right summary overlay
    if let Some((text, color)) = &model.overlay_text {
        let lines: Vec<&str> = text.lines().collect();
        let box_w = px(310.0).min(plot_rect.size.width - px(16.0));
        let box_h = px(lines.len() as f32 * 16.0 + 10.0);
        let box_bounds = Bounds {
            origin: point(plot_rect.right() - box_w - px(8.0), plot_rect.top() + px(8.0)),
            size: size(box_w, box_h),
        };
        let mut bg = palette.surface;
        bg.a = 0.85;
        window.paint_quad(quad(box_bounds, px(4.0), bg, px(1.0), palette.border, Default::default()));
        for (i, line) in lines.iter().enumerate() {
            draw_label(
                line,
                point(box_bounds.left() + px(8.0), box_bounds.top() + px(5.0 + i as f32 * 16.0)),
                box_w - px(16.0),
                TextAlign::Right,
                px(10.5),
                mono_font,
                *color,
                window,
                cx,
            );
        }
    }

    // Hover coordinate pill in bottom-left of plot frame
    if let Some((dx, dy)) = hover_data {
        let readout = format!("x {}   y {}", format_readout(dx), format_readout(dy));
        let pill_w = px(188.0);
        let pill_h = px(20.0);
        let pill_bounds = Bounds {
            origin: point(plot_rect.left() + px(8.0), plot_rect.bottom() - pill_h - px(8.0)),
            size: size(pill_w, pill_h),
        };
        let mut bg = palette.raised;
        bg.a = 0.92;
        window.paint_quad(quad(pill_bounds, px(4.0), bg, px(1.0), palette.border, Default::default()));
        draw_label(
            &readout,
            point(pill_bounds.left() + px(8.0), pill_bounds.top() + px(3.0)),
            pill_w - px(16.0),
            TextAlign::Left,
            px(10.0),
            mono_font,
            palette.text,
            window,
            cx,
        );
    }

    // Legend box
    let legend_items: Vec<_> = model.series.iter().filter_map(|s| s.label.as_ref().map(|l| (l.as_ref(), s))).collect();
    if model.legend != LegendCorner::None && !legend_items.is_empty() {
        let row_h = 16.0;
        let leg_w = px(108.0);
        let leg_h = px(legend_items.len() as f32 * row_h + 10.0);
        let origin = match model.legend {
            LegendCorner::TopRight => point(plot_rect.right() - leg_w - px(10.0), plot_rect.top() + px(10.0)),
            LegendCorner::BottomRight => {
                point(plot_rect.right() - leg_w - px(10.0), plot_rect.bottom() - leg_h - px(10.0))
            }
            LegendCorner::None => unreachable!(),
        };
        let leg_bounds = Bounds { origin, size: size(leg_w, leg_h) };
        let mut bg = palette.surface;
        bg.a = 0.88;
        window.paint_quad(quad(leg_bounds, px(4.0), bg, px(1.0), palette.border, Default::default()));
        for (i, (label, series)) in legend_items.iter().enumerate() {
            let cy_pos = leg_bounds.top() + px(12.0 + i as f32 * row_h);
            let mut b = PathBuilder::stroke(px(series.line_width.max(1.8)));
            if series.stroke == StrokeStyle::Dashed {
                b = b.dash_array(&[px(4.0), px(3.0)]);
            }
            b.move_to(point(leg_bounds.left() + px(8.0), cy_pos));
            b.line_to(point(leg_bounds.left() + px(26.0), cy_pos));
            if let Ok(path) = b.build() {
                window.paint_path(path, series.color);
            }
            draw_label(
                label,
                point(leg_bounds.left() + px(32.0), cy_pos - px(7.0)),
                leg_w - px(38.0),
                TextAlign::Left,
                px(10.0),
                ui_font,
                palette.muted,
                window,
                cx,
            );
        }
    }
}

fn paint_circle(
    center: Point<Pixels>,
    radius: Pixels,
    color: gpui::Hsla,
    fill: bool,
    stroke_width: Pixels,
    window: &mut Window,
) {
    let mut b = if fill { PathBuilder::fill() } else { PathBuilder::stroke(stroke_width) };
    let r = point(radius, radius);
    b.move_to(point(center.x + radius, center.y));
    b.arc_to(r, px(0.0), false, false, point(center.x - radius, center.y));
    b.arc_to(r, px(0.0), false, false, point(center.x + radius, center.y));
    b.close();
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_label(
    text: &str,
    origin: Point<Pixels>,
    width: Pixels,
    align: TextAlign,
    font_size: Pixels,
    font: &Font,
    color: gpui::Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    if text.is_empty() {
        return;
    }
    let shared: SharedString = text.to_string().into();
    let run = TextRun {
        len: shared.len(),
        font: font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(shared, font_size, &[run], None);
    let _ = line.paint(origin, font_size * 1.3, align, Some(width), window, cx);
}

fn format_readout(value: f64) -> String {
    if value.abs() < 1.0e-9 {
        return "0.000".to_string();
    }
    if value.abs() >= 100.0 {
        format!("{value:.1}")
    } else if value.abs() >= 10.0 {
        format!("{value:.2}")
    } else if value.abs() >= 0.01 {
        format!("{value:.3}")
    } else {
        format!("{value:.2e}")
    }
}
