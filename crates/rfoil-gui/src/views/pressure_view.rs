//! Pressure coefficient view with a linked true-aspect airfoil and boundary-layer strip.

use std::ops::RangeInclusive;

use gpui::{
    div, px, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Subscription,
    Window,
};
use rfoil_core::analysis::BoundaryLayerSide;

use crate::plot_engine::{
    LegendCorner, LinkedAxis, MarkerShape, PlotModel, PlotSeries, PlotView, RefAxis, ReferenceLine,
};
use crate::polar::lift_to_drag;
use crate::session::{Session, SessionEvent, Solution};
use crate::theme;

/// Critical pressure coefficient where the local flow reaches Mach 1.
pub fn sonic_cp(mach: f64) -> f64 {
    let gamma = 1.4;
    let stagnation = (1.0 + 0.5 * (gamma - 1.0) * mach * mach) / (1.0 + 0.5 * (gamma - 1.0));
    2.0 / (gamma * mach * mach) * (stagnation.powf(gamma / (gamma - 1.0)) - 1.0)
}

/// Upper (TE -> LE) and lower (LE -> TE) surface index ranges split at minimum `x`.
pub fn split_at_leading_edge(x: &[f64]) -> (RangeInclusive<usize>, RangeInclusive<usize>) {
    if x.is_empty() {
        return (0..=0, 0..=0);
    }
    let ile = x.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i).unwrap_or(0);
    (0..=ile, ile..=x.len() - 1)
}

/// Surface coordinates offset outward by displacement thickness `δ*` up to the TE.
///
/// `outward` is `+1.0` for the upper surface and `-1.0` for the lower surface
/// (both sides run from stagnation toward the trailing edge).
pub fn displacement_surface(side: &BoundaryLayerSide, outward: f64) -> (Vec<f64>, Vec<f64>) {
    let end = (side.te + 1).min(side.x.len()).min(side.y.len()).min(side.dstar.len());
    let x = &side.x[..end];
    let y = &side.y[..end];
    let d = &side.dstar[..end];
    if end < 2 {
        return (x.to_vec(), y.to_vec());
    }
    let tx = gradient(x);
    let ty = gradient(y);
    let mut ox = Vec::with_capacity(end);
    let mut oy = Vec::with_capacity(end);
    for i in 0..end {
        let mut norm = tx[i].hypot(ty[i]);
        if norm == 0.0 {
            norm = 1.0;
        }
        let nx = -outward * ty[i] / norm;
        let ny = outward * tx[i] / norm;
        ox.push(x[i] + d[i] * nx);
        oy.push(y[i] + d[i] * ny);
    }
    (ox, oy)
}

/// First-order numerical gradient matching `numpy.gradient` (central interior, one-sided ends).
fn gradient(values: &[f64]) -> Vec<f64> {
    let n = values.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![0.0];
    }
    let mut out = Vec::with_capacity(n);
    out.push(values[1] - values[0]);
    for i in 1..n - 1 {
        out.push(0.5 * (values[i + 1] - values[i - 1]));
    }
    out.push(values[n - 1] - values[n - 2]);
    out
}

/// Linear interpolation along a sequence sorted in ascending `x`.
fn interp_ascending(x_sorted: &[f64], y_sorted: &[f64], target_x: f64) -> f64 {
    if x_sorted.is_empty() {
        return 0.0;
    }
    if target_x <= x_sorted[0] {
        return y_sorted[0];
    }
    if target_x >= x_sorted[x_sorted.len() - 1] {
        return y_sorted[y_sorted.len() - 1];
    }
    for i in 0..x_sorted.len() - 1 {
        let x0 = x_sorted[i];
        let x1 = x_sorted[i + 1];
        if target_x >= x0 && target_x <= x1 {
            let denom = x1 - x0;
            if denom.abs() < 1.0e-12 {
                return y_sorted[i];
            }
            let t = (target_x - x0) / denom;
            return y_sorted[i] + t * (y_sorted[i + 1] - y_sorted[i]);
        }
    }
    y_sorted[y_sorted.len() - 1]
}

/// Stacked Cp distribution and linked airfoil/BL geometry view.
pub struct PressureView {
    session: Entity<Session>,
    x_link: Entity<LinkedAxis>,
    cp_plot: Entity<PlotView>,
    geom_plot: Entity<PlotView>,
    _subscription: Subscription,
}

impl PressureView {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let x_link = cx.new(|_| LinkedAxis::new());
        let cp_plot = cx.new(|cx| PlotView::new("cp-plot", "plot-cp", Some(x_link.clone()), None, cx));
        let geom_plot = cx.new(|cx| PlotView::new("cp-geom-plot", "plot-cp-geom", Some(x_link.clone()), None, cx));

        let subscription = cx.subscribe(&session, |this, _, event: &SessionEvent, cx| match event {
            SessionEvent::AirfoilChanged | SessionEvent::Solved => this.rebuild(cx),
            _ => {}
        });

        let mut view = Self { session, x_link, cp_plot, geom_plot, _subscription: subscription };
        view.rebuild(cx);
        view
    }

    pub fn cp_plot(&self) -> &Entity<PlotView> {
        &self.cp_plot
    }

    pub fn geom_plot(&self) -> &Entity<PlotView> {
        &self.geom_plot
    }

    pub fn reset_views(&mut self, cx: &mut Context<Self>) {
        self.cp_plot.update(cx, |p, cx| p.reset_view(cx));
        self.geom_plot.update(cx, |p, cx| p.reset_view(cx));
    }

    pub fn refresh_theme(&mut self, cx: &mut Context<Self>) {
        self.rebuild(cx);
    }

    pub fn rebuild(&mut self, cx: &mut Context<Self>) {
        let palette = theme::palette(cx);
        let (panels_x, panels_y, last_solution) = {
            let s = self.session.read(cx);
            let (px, py) = s.panels();
            (px.to_vec(), py.to_vec(), s.last().cloned())
        };

        let y_min = panels_y.iter().copied().fold(f64::INFINITY, f64::min);
        let y_max = panels_y.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let y_center = if y_min.is_finite() && y_max.is_finite() { 0.5 * (y_min + y_max) } else { 0.0 };

        let mut cp_model = PlotModel {
            x_label: "".into(),
            y_label: "Cp".into(),
            invert_y: true,
            aspect_locked: false,
            show_x_ticks: false,
            show_y_ticks: true,
            show_grid: true,
            legend: LegendCorner::BottomRight,
            default_x_range: Some((-0.05, 1.15)),
            reference_lines: vec![ReferenceLine {
                axis: RefAxis::Horizontal,
                value: 0.0,
                color: palette.border,
                dashed: false,
                label: None,
            }],
            ..PlotModel::default()
        };

        let mut geom_x = panels_x.clone();
        let mut geom_y = panels_y.clone();
        if let (Some(&x0), Some(&y0)) = (panels_x.first(), panels_y.first()) {
            geom_x.push(x0);
            geom_y.push(y0);
        }

        let mut geom_model = PlotModel {
            x_label: "x/c".into(),
            y_label: "".into(),
            invert_y: false,
            aspect_locked: true,
            show_x_ticks: true,
            show_y_ticks: false,
            show_grid: false,
            default_x_range: Some((-0.05, 1.15)),
            series: vec![PlotSeries::line(geom_x, geom_y, palette.text, 1.4)],
            ..PlotModel::default()
        };

        if let Some(solution) = last_solution {
            self.populate_solution(&mut cp_model, &mut geom_model, &panels_x, &panels_y, &solution, &palette);
        } else {
            cp_model.default_y_range = Some((-2.0, 1.2));
            cp_model.empty_hint = Some("Press Solve Point (Ctrl+Enter) to compute Cp".into());
        }

        self.x_link.update(cx, |_, _| {});
        self.cp_plot.update(cx, |plot, cx| plot.set_model(cp_model, cx));
        self.geom_plot.update(cx, |plot, cx| {
            plot.set_y_center_hint(Some(y_center));
            plot.set_model(geom_model, cx);
        });
    }

    fn populate_solution(
        &self,
        cp_model: &mut PlotModel,
        geom_model: &mut PlotModel,
        panels_x: &[f64],
        panels_y: &[f64],
        solution: &Solution,
        palette: &theme::AeroPalette,
    ) {
        let surface = &solution.surface;
        let point = &solution.point;
        let n = surface.airfoil_nodes.min(surface.x.len());
        let (upper, lower) = split_at_leading_edge(&surface.x[..n]);

        if point.viscous {
            cp_model.series.push(
                PlotSeries::line(surface.x[..n].to_vec(), surface.cp_inviscid[..n].to_vec(), palette.inviscid, 1.3)
                    .dashed()
                    .with_label("inviscid"),
            );
        }

        cp_model.series.push(
            PlotSeries::line(surface.x[upper.clone()].to_vec(), surface.cp_viscous[upper].to_vec(), palette.upper, 2.0)
                .with_label("upper"),
        );
        cp_model.series.push(
            PlotSeries::line(surface.x[lower.clone()].to_vec(), surface.cp_viscous[lower].to_vec(), palette.lower, 2.0)
                .with_label("lower"),
        );

        if point.viscous && surface.x.len() > n && n > 0 {
            cp_model.series.push(
                PlotSeries::line(surface.x[n - 1..].to_vec(), surface.cp_viscous[n - 1..].to_vec(), palette.lower, 1.2)
                    .dashed(),
            );
        }

        if point.mach > 0.0 {
            cp_model.reference_lines.push(ReferenceLine {
                axis: RefAxis::Horizontal,
                value: sonic_cp(point.mach),
                color: palette.bad,
                dashed: true,
                label: Some("Cp*".into()),
            });
        }

        let mut summary = format!("α = {:.2}°    CL = {:.4}    CM = {:.4}", point.alpha, point.cl, point.cm);
        if point.viscous {
            let ld_str = lift_to_drag(point).map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".to_string());
            summary.push_str(&format!("\nCD = {:.5}    L/D = {ld_str}    Re = {:.0}", point.cd, point.reynolds));
        }
        if !point.converged {
            summary.push_str("\n(not converged)");
        }
        let summary_color = if point.converged { palette.text } else { palette.bad };
        cp_model.overlay_text = Some((summary.into(), summary_color));

        if let Some(bl) = &solution.boundary_layer {
            let (ux, uy) = displacement_surface(&bl.top, 1.0);
            let (lx, ly) = displacement_surface(&bl.bottom, -1.0);
            geom_model.series.push(PlotSeries::line(ux, uy, palette.upper, 1.1).dashed());
            geom_model.series.push(PlotSeries::line(lx, ly, palette.lower, 1.1).dashed());
            if !solution.wake_x.is_empty() {
                geom_model.series.push(PlotSeries::line(
                    solution.wake_x.clone(),
                    solution.wake_y.clone(),
                    palette.inviscid,
                    1.0,
                ));
            }

            let (p_upper, p_lower) = split_at_leading_edge(panels_x);
            let mut dot_x = Vec::new();
            let mut dot_y = Vec::new();
            if point.xtr_top < 0.999 {
                let xu: Vec<f64> = panels_x[p_upper.clone()].iter().rev().copied().collect();
                let yu: Vec<f64> = panels_y[p_upper].iter().rev().copied().collect();
                dot_x.push(point.xtr_top);
                dot_y.push(interp_ascending(&xu, &yu, point.xtr_top));
            }
            if point.xtr_bottom < 0.999 {
                let xl = &panels_x[p_lower.clone()];
                let yl = &panels_y[p_lower];
                dot_x.push(point.xtr_bottom);
                dot_y.push(interp_ascending(xl, yl, point.xtr_bottom));
            }
            if !dot_x.is_empty() {
                geom_model.series.push(
                    PlotSeries::line(dot_x, dot_y, palette.good, 0.0)
                        .no_line()
                        .with_marker(MarkerShape::FilledCircle(4.0)),
                );
            }
        }
    }
}

impl Render for PressureView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .gap(px(4.0))
            .bg(palette.bg)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .rounded(px(6.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(palette.border)
                    .child(self.cp_plot.clone()),
            )
            .child(
                div()
                    .h(px(210.0))
                    .flex_none()
                    .rounded(px(6.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(palette.border)
                    .child(self.geom_plot.clone()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sonic_cp_matches_isentropic_formula() {
        // At M = 0.5, gamma = 1.4, Cp* ≈ -2.1328
        let cp = sonic_cp(0.5);
        assert!((cp - (-2.1328)).abs() < 1.0e-3, "cp*={cp}");
    }

    #[test]
    fn split_at_leading_edge_splits_upper_and_lower() {
        let x = [1.0, 0.5, 0.0, 0.5, 1.0];
        let (upper, lower) = split_at_leading_edge(&x);
        assert_eq!(upper, 0..=2);
        assert_eq!(lower, 2..=4);
    }

    #[test]
    fn displacement_surface_offsets_along_outward_normal() {
        let side = BoundaryLayerSide {
            x: vec![0.0, 0.5, 1.0],
            y: vec![0.0, 0.0, 0.0],
            dstar: vec![0.01, 0.02, 0.03],
            te: 2,
            ..Default::default()
        };
        let (ux, uy) = displacement_surface(&side, 1.0);
        assert_eq!(ux, vec![0.0, 0.5, 1.0]);
        assert!((uy[1] - 0.02).abs() < 1.0e-12);
        let (_, ly) = displacement_surface(&side, -1.0);
        assert!((ly[1] - (-0.02)).abs() < 1.0e-12);
    }
}
