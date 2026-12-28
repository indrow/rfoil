//! Paneled airfoil geometry view with nodes, mean camber line and wake at 1:1 aspect ratio.

use std::f64::consts::PI;

use gpui::{
    div, px, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Subscription,
    Window,
};
use gpui_component::button::Button;
use gpui_component::ActiveTheme as _;
use gpui_component::Sizable as _;

use crate::plot_engine::{LegendCorner, MarkerShape, PlotModel, PlotSeries, PlotView};
use crate::session::{Session, SessionEvent};
use crate::theme;

/// Approximate camber line: midpoint of upper and lower surfaces at cosine-spaced `x`.
pub fn mean_line(x: &[f64], y: &[f64], samples: usize) -> (Vec<f64>, Vec<f64>) {
    if x.len() < 3 || x.len() != y.len() || samples < 2 {
        return (Vec::new(), Vec::new());
    }
    let ile = x.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i).unwrap_or(0);
    let xu: Vec<f64> = x[..=ile].iter().rev().copied().collect();
    let yu: Vec<f64> = y[..=ile].iter().rev().copied().collect();
    let xl = &x[ile..];
    let yl = &y[ile..];
    let x_start = x[ile];
    let x_end = xu.last().copied().unwrap_or(x_start).min(xl.last().copied().unwrap_or(x_start));
    let span = x_end - x_start;

    let mut xs = Vec::with_capacity(samples);
    let mut ys = Vec::with_capacity(samples);
    for i in 0..samples {
        let theta = PI * i as f64 / (samples - 1) as f64;
        let xi = 0.5 * (1.0 - theta.cos()) * span + x_start;
        xs.push(xi);
        ys.push(0.5 * (interp_sorted(&xu, &yu, xi) + interp_sorted(xl, yl, xi)));
    }
    (xs, ys)
}

fn interp_sorted(xs: &[f64], ys: &[f64], target: f64) -> f64 {
    if xs.is_empty() {
        return 0.0;
    }
    if target <= xs[0] {
        return ys[0];
    }
    if target >= xs[xs.len() - 1] {
        return ys[ys.len() - 1];
    }
    for i in 0..xs.len() - 1 {
        if target >= xs[i] && target <= xs[i + 1] {
            let d = xs[i + 1] - xs[i];
            if d.abs() < 1.0e-12 {
                return ys[i];
            }
            return ys[i] + (target - xs[i]) / d * (ys[i + 1] - ys[i]);
        }
    }
    ys[ys.len() - 1]
}

/// True-aspect plot displaying the airfoil contour, panel nodes, mean camber line and wake.
pub struct GeometryView {
    session: Entity<Session>,
    plot: Entity<PlotView>,
    _subscription: Subscription,
}

impl GeometryView {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let plot = cx.new(|cx| PlotView::new("geometry-plot", "plot-geometry", None, None, cx));
        let subscription = cx.subscribe(&session, |this, _, event: &SessionEvent, cx| match event {
            SessionEvent::AirfoilChanged | SessionEvent::Solved => this.rebuild(cx),
            _ => {}
        });
        let mut view = Self { session, plot, _subscription: subscription };
        view.rebuild(cx);
        view
    }

    pub fn plot(&self) -> &Entity<PlotView> {
        &self.plot
    }

    pub fn reset_view(&mut self, cx: &mut Context<Self>) {
        self.plot.update(cx, |p, cx| p.reset_view(cx));
    }

    pub fn refresh_theme(&mut self, cx: &mut Context<Self>) {
        self.rebuild(cx);
    }

    pub fn rebuild(&mut self, cx: &mut Context<Self>) {
        let palette = theme::palette(cx);
        let (panels_x, panels_y, wake) = {
            let s = self.session.read(cx);
            let (px, py) = s.panels();
            let wake = s.last().map(|sol| (sol.wake_x.clone(), sol.wake_y.clone()));
            (px.to_vec(), py.to_vec(), wake)
        };

        let y_min = panels_y.iter().copied().fold(f64::INFINITY, f64::min);
        let y_max = panels_y.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let y_center = if y_min.is_finite() && y_max.is_finite() { 0.5 * (y_min + y_max) } else { 0.0 };

        let mut outline_x = panels_x.clone();
        let mut outline_y = panels_y.clone();
        if let (Some(&x0), Some(&y0)) = (panels_x.first(), panels_y.first()) {
            outline_x.push(x0);
            outline_y.push(y0);
        }

        let (mx, my) = mean_line(&panels_x, &panels_y, 120);
        let mut model = PlotModel {
            x_label: "x/c".into(),
            y_label: "y/c".into(),
            aspect_locked: true,
            show_grid: true,
            legend: LegendCorner::TopRight,
            default_x_range: Some((-0.08, 1.15)),
            series: vec![
                PlotSeries::line(outline_x, outline_y, palette.text, 1.4).with_label("contour"),
                PlotSeries::line(mx, my, palette.lower, 1.2).dashed().with_label("camber"),
                PlotSeries::line(panels_x, panels_y, palette.accent, 0.0)
                    .no_line()
                    .with_marker(MarkerShape::FilledCircle(2.2))
                    .with_label("nodes"),
            ],
            ..PlotModel::default()
        };

        if let Some((wx, wy)) = wake {
            if !wx.is_empty() {
                model.series.push(
                    PlotSeries::line(wx, wy, palette.inviscid, 1.0)
                        .with_marker(MarkerShape::FilledCircle(1.8))
                        .with_label("wake"),
                );
            }
        }

        self.plot.update(cx, |p, cx| {
            p.set_y_center_hint(Some(y_center));
            p.set_model(model, cx);
        });
    }
}

impl Render for GeometryView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let (name, node_count, shape) = {
            let s = self.session.read(cx);
            (s.airfoil().name.clone(), s.panels().0.len(), *s.shape())
        };

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(6.0))
            .bg(palette.surface)
            .border_1()
            .border_color(palette.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).text_color(palette.text).child(name))
                    .child(
                        div()
                            .text_xs()
                            .font_family(mono.clone())
                            .text_color(palette.muted)
                            .child(format!("{node_count} nodes")),
                    )
                    .child(div().text_xs().font_family(mono.clone()).text_color(palette.muted).child(format!(
                        "t/c {:.2}% @ {:.3}",
                        100.0 * shape.thickness,
                        shape.x_thickness
                    )))
                    .child(div().text_xs().font_family(mono).text_color(palette.muted).child(format!(
                        "camber {:.2}% @ {:.3}",
                        100.0 * shape.camber,
                        shape.x_camber
                    ))),
            )
            .child(
                Button::new("geom-reset-zoom")
                    .label("Reset Zoom")
                    .xsmall()
                    .on_click(cx.listener(|this, _, _, cx| this.reset_view(cx))),
            );

        div().flex().flex_col().size_full().gap(px(8.0)).bg(palette.bg).child(header).child(
            div()
                .flex_1()
                .min_h_0()
                .rounded(px(6.0))
                .overflow_hidden()
                .border_1()
                .border_color(palette.border)
                .child(self.plot.clone()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfoil_core::Airfoil;

    #[test]
    fn mean_line_of_symmetric_airfoil_is_zero() {
        let foil = Airfoil::naca("0012").unwrap();
        let (mx, my) = mean_line(&foil.x, &foil.y, 40);
        assert_eq!(mx.len(), 40);
        assert!(my.iter().all(|&y| y.abs() < 1.0e-3));
    }

    #[test]
    fn mean_line_of_cambered_airfoil_is_positive() {
        let foil = Airfoil::naca("4412").unwrap();
        let (_, my) = mean_line(&foil.x, &foil.y, 40);
        let peak = my.iter().copied().fold(0.0_f64, f64::max);
        assert!((peak - 0.04).abs() < 0.005, "peak={peak}");
    }
}
