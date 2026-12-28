//! Single-point solve, sequence sweep, progress indicator and KPI telemetry grid.

use gpui::{
    div, px, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputState};
use gpui_component::progress::Progress;
use gpui_component::ActiveTheme as _;
use gpui_component::{Disableable as _, Sizable as _};

use crate::panels::{card, form_row, parse_clamped};
use crate::polar::lift_to_drag;
use crate::session::{Session, SessionEvent, SolveTarget};
use crate::theme::{self, AeroPalette};

/// Sidebar card for executing operating points/sweeps and inspecting results.
pub struct AnalysisPanel {
    session: Entity<Session>,
    mode: SolveTarget,
    value_input: Entity<InputState>,
    start_input: Entity<InputState>,
    end_input: Entity<InputState>,
    step_input: Entity<InputState>,
    _subscription: Subscription,
}

impl AnalysisPanel {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let value_input = cx.new(|cx| InputState::new(window, cx).default_value("4.00"));
        let start_input = cx.new(|cx| InputState::new(window, cx).default_value("-4.00"));
        let end_input = cx.new(|cx| InputState::new(window, cx).default_value("14.00"));
        let step_input = cx.new(|cx| InputState::new(window, cx).default_value("1.00"));

        let subscription = cx.subscribe(&session, |_, _, event: &SessionEvent, cx| match event {
            SessionEvent::Solved | SessionEvent::BusyChanged(_) | SessionEvent::AirfoilChanged => cx.notify(),
            _ => {}
        });

        Self {
            session,
            mode: SolveTarget::Alpha,
            value_input,
            start_input,
            end_input,
            step_input,
            _subscription: subscription,
        }
    }

    pub fn mode(&self) -> SolveTarget {
        self.mode
    }

    pub fn value_input(&self) -> &Entity<InputState> {
        &self.value_input
    }

    pub fn start_input(&self) -> &Entity<InputState> {
        &self.start_input
    }

    pub fn end_input(&self) -> &Entity<InputState> {
        &self.end_input
    }

    pub fn step_input(&self) -> &Entity<InputState> {
        &self.step_input
    }

    pub fn set_mode(&mut self, mode: SolveTarget, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        let (value, start, end, step) = match mode {
            SolveTarget::Alpha => ("4.00", "-4.00", "14.00", "1.00"),
            SolveTarget::Cl => ("0.50", "0.00", "1.20", "0.10"),
        };
        self.value_input.update(cx, |s, cx| s.set_value(value, window, cx));
        self.start_input.update(cx, |s, cx| s.set_value(start, window, cx));
        self.end_input.update(cx, |s, cx| s.set_value(end, window, cx));
        self.step_input.update(cx, |s, cx| s.set_value(step, window, cx));
        cx.notify();
    }

    fn bounds(&self) -> (f64, f64) {
        match self.mode {
            SolveTarget::Alpha => (-30.0, 30.0),
            SolveTarget::Cl => (-2.0, 3.0),
        }
    }

    pub fn trigger_solve_point(&mut self, cx: &mut Context<Self>) {
        let (lo, hi) = self.bounds();
        let default_val = match self.mode {
            SolveTarget::Alpha => 4.0,
            SolveTarget::Cl => 0.5,
        };
        let value = parse_clamped(&self.value_input.read(cx).value(), lo, hi).unwrap_or(default_val);
        self.session.update(cx, |s, cx| match self.mode {
            SolveTarget::Alpha => s.run_alpha(value, None, 1.0, cx),
            SolveTarget::Cl => s.run_cl(value, None, 0.1, cx),
        });
    }

    pub fn trigger_run_sequence(&mut self, cx: &mut Context<Self>) {
        let (lo, hi) = self.bounds();
        let (def_start, def_end, def_step) = match self.mode {
            SolveTarget::Alpha => (-4.0, 14.0, 1.0),
            SolveTarget::Cl => (0.0, 1.2, 0.1),
        };
        let start = parse_clamped(&self.start_input.read(cx).value(), lo, hi).unwrap_or(def_start);
        let end = parse_clamped(&self.end_input.read(cx).value(), lo, hi).unwrap_or(def_end);
        let step = parse_clamped(&self.step_input.read(cx).value(), 0.01, 10.0).unwrap_or(def_step);
        self.session.update(cx, |s, cx| match self.mode {
            SolveTarget::Alpha => s.run_alpha(start, Some(end), step, cx),
            SolveTarget::Cl => s.run_cl(start, Some(end), step, cx),
        });
    }
}

impl Render for AnalysisPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let session = self.session.read(cx);
        let busy = session.busy();
        let progress = session.progress();
        let point = session.last().map(|s| s.point);

        let badge: SharedString = match point {
            None => "Idle".into(),
            Some(p) if !p.viscous => "Inviscid".into(),
            Some(p) if p.converged => "Converged".into(),
            Some(_) => "Not converged".into(),
        };

        let mode_row = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                div().flex_1().debug_selector(|| "btn-mode-alpha".into()).child(
                    Button::new("mode-alpha")
                        .label("Angle α")
                        .small()
                        .w_full()
                        .with_variant(if self.mode == SolveTarget::Alpha {
                            gpui_component::button::ButtonVariant::Primary
                        } else {
                            gpui_component::button::ButtonVariant::Secondary
                        })
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, window, cx| this.set_mode(SolveTarget::Alpha, window, cx))),
                ),
            )
            .child(
                div().flex_1().debug_selector(|| "btn-mode-cl".into()).child(
                    Button::new("mode-cl")
                        .label("Lift CL")
                        .small()
                        .w_full()
                        .with_variant(if self.mode == SolveTarget::Cl {
                            gpui_component::button::ButtonVariant::Primary
                        } else {
                            gpui_component::button::ButtonVariant::Secondary
                        })
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, window, cx| this.set_mode(SolveTarget::Cl, window, cx))),
                ),
            );

        let seq_inputs = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .child(div().flex_1().min_w_0().child(Input::new(&self.start_input).small().disabled(busy)))
                    .child(div().flex_1().min_w_0().child(Input::new(&self.end_input).small().disabled(busy)))
                    .child(div().flex_1().min_w_0().child(Input::new(&self.step_input).small().disabled(busy))),
            )
            .child(
                div().flex().gap(px(6.0)).children(
                    ["start", "end", "step"]
                        .into_iter()
                        .map(|lbl| div().flex_1().text_xs().text_color(palette.muted).text_center().child(lbl)),
                ),
            );

        let seq_actions = div()
            .flex()
            .gap(px(6.0))
            .child(
                div().flex_1().debug_selector(|| "btn-run-sequence".into()).child(
                    Button::new("run-sequence")
                        .label("Run Sequence")
                        .small()
                        .w_full()
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.trigger_run_sequence(cx))),
                ),
            )
            .child(div().debug_selector(|| "btn-stop".into()).child(
                Button::new("stop-solve").label("Stop").small().danger().disabled(!busy).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.session.update(cx, |s, _| s.stop());
                    },
                )),
            ));

        let (pct, loading) = match (busy, progress) {
            (true, None) => (0.0, true),
            (_, Some((done, total))) if total > 0 => (done as f32 / total as f32 * 100.0, false),
            _ => (0.0, false),
        };

        let value_color = match point {
            Some(p) if !p.converged => palette.bad,
            _ => palette.text,
        };

        let dash = "—".to_string();
        let (alpha_s, cl_s, cd_s, cm_s, ld_s, xtr_t_s, xtr_b_s, iter_s) = match point {
            Some(p) => (
                format!("{:.3}°", p.alpha),
                format!("{:.4}", p.cl),
                if p.viscous { format!("{:.5}", p.cd) } else { dash.clone() },
                format!("{:.4}", p.cm),
                lift_to_drag(&p).map(|v| format!("{v:.1}")).unwrap_or_else(|| dash.clone()),
                if p.viscous { format!("{:.4}", p.xtr_top) } else { dash.clone() },
                if p.viscous { format!("{:.4}", p.xtr_bottom) } else { dash.clone() },
                if p.viscous { p.iterations.to_string() } else { dash.clone() },
            ),
            None => {
                (dash.clone(), dash.clone(), dash.clone(), dash.clone(), dash.clone(), dash.clone(), dash.clone(), dash)
            }
        };

        let kpi_grid = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(kpi_row(("α", alpha_s), ("CL", cl_s), &palette, mono.clone(), value_color))
            .child(kpi_row(("CD", cd_s), ("CM", cm_s), &palette, mono.clone(), value_color))
            .child(kpi_row(("L/D", ld_s), ("Iter", iter_s), &palette, mono.clone(), value_color))
            .child(kpi_row(("Xtr top", xtr_t_s), ("Xtr bot", xtr_b_s), &palette, mono, value_color));

        let body = vec![
            mode_row.into_any_element(),
            form_row(
                if self.mode == SolveTarget::Alpha { "Alpha (°)" } else { "Target CL" },
                Input::new(&self.value_input).small().disabled(busy),
                &palette,
            ),
            div()
                .debug_selector(|| "btn-solve-point".into())
                .child(
                    Button::new("solve-point")
                        .label("Solve Point")
                        .primary()
                        .small()
                        .w_full()
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.trigger_solve_point(cx))),
                )
                .into_any_element(),
            div().h(px(1.0)).bg(palette.border).into_any_element(),
            seq_inputs.into_any_element(),
            seq_actions.into_any_element(),
            Progress::new("solve-progress").value(pct).loading(loading).xsmall().into_any_element(),
            div().h(px(1.0)).bg(palette.border).into_any_element(),
            kpi_grid.into_any_element(),
        ];

        card("Analysis", Some(badge), &palette, body)
    }
}

fn kpi_row(
    left: (&str, String),
    right: (&str, String),
    palette: &AeroPalette,
    mono: SharedString,
    value_color: gpui::Hsla,
) -> impl IntoElement {
    div().flex().gap(px(6.0)).child(kpi_cell(left.0, left.1, palette, mono.clone(), value_color)).child(kpi_cell(
        right.0,
        right.1,
        palette,
        mono,
        value_color,
    ))
}

fn kpi_cell(
    label: &str,
    value: String,
    palette: &AeroPalette,
    mono: SharedString,
    value_color: gpui::Hsla,
) -> impl IntoElement {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_between()
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(5.0))
        .bg(palette.bg)
        .border_1()
        .border_color(palette.border)
        .child(div().text_xs().text_color(palette.muted).child(label.to_string()))
        .child(div().text_xs().font_family(mono).text_color(value_color).child(value))
}
