//! Airfoil selection, NACA presets, coordinate file actions, flap and paneling controls.

use gpui::{
    div, px, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::ActiveTheme as _;
use gpui_component::{Disableable as _, Sizable as _};
use rfoil_core::PanelingOptions;

use crate::actions::{OpenAirfoil, SaveAirfoil};
use crate::panels::{card, form_row, parse_clamped};
use crate::polar::format_compact;
use crate::session::{Session, SessionEvent};
use crate::theme;

const NACA_PRESETS: [&str; 4] = ["0012", "2412", "4412", "23012"];

/// Sidebar card for generating, loading, saving, flapping and repaneling airfoils.
pub struct AirfoilPanel {
    session: Entity<Session>,
    naca_input: Entity<InputState>,
    hinge_x_input: Entity<InputState>,
    hinge_height_input: Entity<InputState>,
    deflection_input: Entity<InputState>,
    nodes_input: Entity<InputState>,
    bunching_input: Entity<InputState>,
    te_ratio_input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl AirfoilPanel {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let paneling = session.read(cx).paneling().clone();
        let naca_input = cx.new(|cx| InputState::new(window, cx).placeholder("NACA 4/5-digit, e.g. 4412"));
        let hinge_x_input = cx.new(|cx| InputState::new(window, cx).default_value("0.75"));
        let hinge_height_input = cx.new(|cx| InputState::new(window, cx).default_value("0.5"));
        let deflection_input = cx.new(|cx| InputState::new(window, cx).default_value("0"));
        let nodes_input = cx.new(|cx| InputState::new(window, cx).default_value(paneling.nodes.to_string()));
        let bunching_input =
            cx.new(|cx| InputState::new(window, cx).default_value(format!("{:.2}", paneling.bunching)));
        let te_ratio_input =
            cx.new(|cx| InputState::new(window, cx).default_value(format!("{:.2}", paneling.te_le_ratio)));

        let sub_session = cx.subscribe(&session, |_, _, event: &SessionEvent, cx| match event {
            SessionEvent::AirfoilChanged | SessionEvent::BusyChanged(_) => cx.notify(),
            _ => {}
        });
        let sub_naca = cx.subscribe(&naca_input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.generate_naca(cx);
            }
        });

        let sub_deflection = cx.subscribe_in(&deflection_input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.apply_flap(window, cx);
            }
        });

        Self {
            session,
            naca_input,
            hinge_x_input,
            hinge_height_input,
            deflection_input,
            nodes_input,
            bunching_input,
            te_ratio_input,
            _subscriptions: vec![sub_session, sub_naca, sub_deflection],
        }
    }

    pub fn naca_input(&self) -> &Entity<InputState> {
        &self.naca_input
    }

    pub fn deflection_input(&self) -> &Entity<InputState> {
        &self.deflection_input
    }

    pub fn nodes_input(&self) -> &Entity<InputState> {
        &self.nodes_input
    }

    pub fn generate_naca(&mut self, cx: &mut Context<Self>) {
        let text = self.naca_input.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        let _ = self.session.update(cx, |s, cx| s.load_naca(&text, cx));
    }

    pub fn load_preset(&mut self, designation: &str, cx: &mut Context<Self>) {
        let _ = self.session.update(cx, |s, cx| s.load_naca(designation, cx));
    }

    pub fn apply_flap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hinge_x = parse_clamped(&self.hinge_x_input.read(cx).value(), 0.01, 0.99).unwrap_or(0.75);
        let height = parse_clamped(&self.hinge_height_input.read(cx).value(), 0.0, 1.0).unwrap_or(0.5);
        let deflection = parse_clamped(&self.deflection_input.read(cx).value(), -60.0, 60.0).unwrap_or(0.0);

        self.hinge_x_input.update(cx, |s, cx| s.set_value(format_compact(hinge_x), window, cx));
        self.hinge_height_input.update(cx, |s, cx| s.set_value(format_compact(height), window, cx));
        self.deflection_input.update(cx, |s, cx| s.set_value(format_compact(deflection), window, cx));

        let _ = self.session.update(cx, |s, cx| s.set_flap(hinge_x, height, deflection, cx));
    }

    pub fn apply_paneling(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.session.read(cx).paneling().clone();
        let nodes = parse_clamped(&self.nodes_input.read(cx).value(), 40.0, 400.0)
            .map(|v| v.round() as usize)
            .unwrap_or(current.nodes);
        let bunching = parse_clamped(&self.bunching_input.read(cx).value(), 0.0, 3.0).unwrap_or(current.bunching);
        let te_le_ratio =
            parse_clamped(&self.te_ratio_input.read(cx).value(), 0.01, 2.0).unwrap_or(current.te_le_ratio);

        self.nodes_input.update(cx, |s, cx| s.set_value(nodes.to_string(), window, cx));
        self.bunching_input.update(cx, |s, cx| s.set_value(format!("{bunching:.2}"), window, cx));
        self.te_ratio_input.update(cx, |s, cx| s.set_value(format!("{te_le_ratio:.2}"), window, cx));

        let paneling = PanelingOptions { nodes, bunching, te_le_ratio, ..current };
        let _ = self.session.update(cx, |s, cx| s.set_paneling(paneling, cx));
    }
}

impl Render for AirfoilPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let session = self.session.read(cx);
        let busy = session.busy();
        let name = session.airfoil().name.clone();
        let shape = *session.shape();
        let node_count = session.panels().0.len();

        let preset_row = div().flex().items_center().gap(px(4.0)).children(NACA_PRESETS.into_iter().map(|code| {
            let selector = format!("preset-{code}");
            let is_active = name == format!("NACA {code}");
            div().flex_1().debug_selector(move || selector.clone()).child(
                Button::new(format!("btn-preset-{code}"))
                    .label(code)
                    .xsmall()
                    .w_full()
                    .outline()
                    .with_variant(if is_active {
                        gpui_component::button::ButtonVariant::Primary
                    } else {
                        gpui_component::button::ButtonVariant::Ghost
                    })
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| this.load_preset(code, cx))),
            )
        }));

        let naca_row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(|| "input-naca".into())
                    .child(Input::new(&self.naca_input).small().disabled(busy)),
            )
            .child(
                div().debug_selector(|| "btn-generate-naca".into()).child(
                    Button::new("generate-naca")
                        .label("Generate")
                        .small()
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.generate_naca(cx))),
                ),
            );

        let file_row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div().flex_1().child(
                    Button::new("airfoil-open")
                        .label("Open…")
                        .small()
                        .w_full()
                        .disabled(busy)
                        .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenAirfoil), cx)),
                ),
            )
            .child(
                div().flex_1().child(
                    Button::new("airfoil-save")
                        .label("Save…")
                        .small()
                        .w_full()
                        .on_click(|_, window, cx| window.dispatch_action(Box::new(SaveAirfoil), cx)),
                ),
            );

        let readout = |text: String| div().text_xs().font_family(mono.clone()).text_color(palette.text).child(text);

        let body = vec![
            naca_row.into_any_element(),
            preset_row.into_any_element(),
            file_row.into_any_element(),
            div().h(px(1.0)).bg(palette.border).into_any_element(),
            form_row("Section", readout(name), &palette),
            form_row(
                "Thickness",
                readout(format!("{:.2}% @ {:.3}", 100.0 * shape.thickness, shape.x_thickness)),
                &palette,
            ),
            form_row("Camber", readout(format!("{:.2}% @ {:.3}", 100.0 * shape.camber, shape.x_camber)), &palette),
            div().h(px(1.0)).bg(palette.border).into_any_element(),
            form_row("Flap hinge x", Input::new(&self.hinge_x_input).small().disabled(busy), &palette),
            form_row("Flap hinge y/t", Input::new(&self.hinge_height_input).small().disabled(busy), &palette),
            form_row("Flap angle (°)", Input::new(&self.deflection_input).small().disabled(busy), &palette),
            div()
                .debug_selector(|| "btn-set-flap".into())
                .child(
                    Button::new("set-flap")
                        .label("Set flap")
                        .small()
                        .w_full()
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, window, cx| this.apply_flap(window, cx))),
                )
                .into_any_element(),
            div().h(px(1.0)).bg(palette.border).into_any_element(),
            form_row("Panel nodes", Input::new(&self.nodes_input).small().disabled(busy), &palette),
            form_row("LE bunching", Input::new(&self.bunching_input).small().disabled(busy), &palette),
            form_row("TE/LE density", Input::new(&self.te_ratio_input).small().disabled(busy), &palette),
            div()
                .debug_selector(|| "btn-repanel".into())
                .child(
                    Button::new("repanel")
                        .label("Repanel")
                        .small()
                        .w_full()
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, window, cx| this.apply_paneling(window, cx))),
                )
                .into_any_element(),
        ];

        card("Airfoil", Some(format!("{node_count} nodes").into()), &palette, body)
    }
}
