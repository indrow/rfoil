//! Flow conditions and viscous solver settings panel.

use gpui::{
    div, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window,
};
use gpui_component::button::Button;
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::select::{Select, SelectEvent, SelectItem, SelectState};
use gpui_component::IndexPath;
use gpui_component::{Disableable as _, Sizable as _};
use rfoil_core::{Scaling, Settings};

use crate::panels::{card, form_row, parse_clamped};
use crate::polar::format_compact;
use crate::session::{Session, SessionEvent};
use crate::theme;

#[derive(Clone, Debug, PartialEq, Eq)]
struct ScalingOption {
    label: SharedString,
    value: Scaling,
}

impl SelectItem for ScalingOption {
    type Value = Scaling;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.value
    }
}

fn scaling_options() -> Vec<ScalingOption> {
    vec![
        ScalingOption { label: "Fixed M, Re (type 1)".into(), value: Scaling::Fixed },
        ScalingOption { label: "Fixed M√CL, Re√CL (type 2)".into(), value: Scaling::FixedLift },
        ScalingOption { label: "Fixed M, Re·CL (type 3)".into(), value: Scaling::FixedLiftAndSpeed },
    ]
}

/// Sidebar card for Reynolds, Mach, scaling, transition trips and iteration limit.
pub struct ConditionsPanel {
    session: Entity<Session>,
    viscous: bool,
    last_viscous_re: f64,
    scaling: Scaling,
    reynolds_input: Entity<InputState>,
    mach_input: Entity<InputState>,
    ncrit_input: Entity<InputState>,
    xtr_top_input: Entity<InputState>,
    xtr_bot_input: Entity<InputState>,
    iterations_input: Entity<InputState>,
    scaling_select: Entity<SelectState<Vec<ScalingOption>>>,
    _subscriptions: Vec<Subscription>,
}

impl ConditionsPanel {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let s = session.read(cx).settings().clone();
        let viscous = s.is_viscous();
        let last_viscous_re = if viscous { s.reynolds } else { 1.0e6 };
        let scaling = s.scaling;
        let selected_idx = match scaling {
            Scaling::Fixed => 0,
            Scaling::FixedLift => 1,
            Scaling::FixedLiftAndSpeed => 2,
        };

        let reynolds_input = cx.new(|cx| InputState::new(window, cx).default_value(format_compact(last_viscous_re)));
        let mach_input = cx.new(|cx| InputState::new(window, cx).default_value(format!("{:.3}", s.mach)));
        let ncrit_input = cx.new(|cx| InputState::new(window, cx).default_value(format!("{:.2}", s.ncrit)));
        let xtr_top_input = cx.new(|cx| InputState::new(window, cx).default_value(format!("{:.3}", s.xtr_top)));
        let xtr_bot_input = cx.new(|cx| InputState::new(window, cx).default_value(format!("{:.3}", s.xtr_bottom)));
        let iterations_input = cx.new(|cx| InputState::new(window, cx).default_value(s.max_iterations.to_string()));
        let scaling_select =
            cx.new(|cx| SelectState::new(scaling_options(), Some(IndexPath::default().row(selected_idx)), window, cx));

        let mut subscriptions = vec![
            cx.subscribe(&session, |_, _, event: &SessionEvent, cx| match event {
                SessionEvent::BusyChanged(_) | SessionEvent::SettingsChanged => cx.notify(),
                _ => {}
            }),
            cx.subscribe_in(&scaling_select, window, |this, _, event: &SelectEvent<Vec<ScalingOption>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.scaling = *value;
                    this.apply(window, cx);
                }
            }),
        ];

        for input in [&reynolds_input, &mach_input, &ncrit_input, &xtr_top_input, &xtr_bot_input, &iterations_input] {
            subscriptions.push(cx.subscribe_in(input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.apply(window, cx);
                }
            }));
        }

        Self {
            session,
            viscous,
            last_viscous_re,
            scaling,
            reynolds_input,
            mach_input,
            ncrit_input,
            xtr_top_input,
            xtr_bot_input,
            iterations_input,
            scaling_select,
            _subscriptions: subscriptions,
        }
    }

    pub fn reynolds_input(&self) -> &Entity<InputState> {
        &self.reynolds_input
    }

    pub fn mach_input(&self) -> &Entity<InputState> {
        &self.mach_input
    }

    pub fn ncrit_input(&self) -> &Entity<InputState> {
        &self.ncrit_input
    }

    pub fn set_viscous(&mut self, viscous: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.viscous = viscous;
        self.apply(window, cx);
    }

    pub fn set_scaling(&mut self, scaling: Scaling, window: &mut Window, cx: &mut Context<Self>) {
        self.scaling = scaling;
        self.apply(window, cx);
    }

    pub fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.session.read(cx).settings().clone();
        let re = parse_clamped(&self.reynolds_input.read(cx).value(), 1.0e3, 1.0e10).unwrap_or(self.last_viscous_re);
        self.last_viscous_re = re;
        let mach = parse_clamped(&self.mach_input.read(cx).value(), 0.0, 0.95).unwrap_or(current.mach);
        let ncrit = parse_clamped(&self.ncrit_input.read(cx).value(), 0.1, 20.0).unwrap_or(current.ncrit);
        let xtr_top = parse_clamped(&self.xtr_top_input.read(cx).value(), 0.0, 1.0).unwrap_or(current.xtr_top);
        let xtr_bottom = parse_clamped(&self.xtr_bot_input.read(cx).value(), 0.0, 1.0).unwrap_or(current.xtr_bottom);
        let max_iterations = parse_clamped(&self.iterations_input.read(cx).value(), 5.0, 500.0)
            .map(|v| v.round() as usize)
            .unwrap_or(current.max_iterations);

        self.reynolds_input.update(cx, |s, cx| s.set_value(format_compact(re), window, cx));
        self.mach_input.update(cx, |s, cx| s.set_value(format!("{mach:.3}"), window, cx));
        self.ncrit_input.update(cx, |s, cx| s.set_value(format!("{ncrit:.2}"), window, cx));
        self.xtr_top_input.update(cx, |s, cx| s.set_value(format!("{xtr_top:.3}"), window, cx));
        self.xtr_bot_input.update(cx, |s, cx| s.set_value(format!("{xtr_bottom:.3}"), window, cx));
        self.iterations_input.update(cx, |s, cx| s.set_value(max_iterations.to_string(), window, cx));

        let settings = Settings {
            reynolds: if self.viscous { re } else { 0.0 },
            mach,
            scaling: self.scaling,
            ncrit,
            xtr_top,
            xtr_bottom,
            max_iterations,
            ..current
        };
        self.session.update(cx, |s, cx| s.set_settings(settings, cx));
    }
}

impl Render for ConditionsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let busy = self.session.read(cx).busy();
        let viscous_enabled = self.viscous && !busy;
        let badge: SharedString = if self.viscous {
            format!("Re {}", format_compact(self.last_viscous_re)).into()
        } else {
            "Inviscid".into()
        };

        let body = vec![
            div()
                .debug_selector(|| "chk-viscous".into())
                .child(
                    Checkbox::new("viscous-toggle")
                        .label("Viscous flow")
                        .checked(self.viscous)
                        .disabled(busy)
                        .on_change(cx.listener(|this, checked: &bool, window, cx| {
                            this.set_viscous(*checked, window, cx);
                        })),
                )
                .into_any_element(),
            form_row("Reynolds", Input::new(&self.reynolds_input).small().disabled(!viscous_enabled), &palette),
            form_row("Mach", Input::new(&self.mach_input).small().disabled(busy), &palette),
            form_row("Scaling", Select::new(&self.scaling_select).small().disabled(busy), &palette),
            form_row("Ncrit", Input::new(&self.ncrit_input).small().disabled(!viscous_enabled), &palette),
            form_row("Trip top x/c", Input::new(&self.xtr_top_input).small().disabled(!viscous_enabled), &palette),
            form_row("Trip bot x/c", Input::new(&self.xtr_bot_input).small().disabled(!viscous_enabled), &palette),
            form_row("Max iter", Input::new(&self.iterations_input).small().disabled(!viscous_enabled), &palette),
            div()
                .debug_selector(|| "btn-reset-bl".into())
                .child(
                    Button::new("reset-bl")
                        .label("Re-initialise BL")
                        .small()
                        .w_full()
                        .disabled(!viscous_enabled)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.session.update(cx, |s, cx| s.reset_boundary_layer(cx));
                        })),
                )
                .into_any_element(),
        ];

        card("Conditions", Some(badge), &palette, body)
    }
}
