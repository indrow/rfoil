//! Scrollable monospace solver log showing Newton iterations and messages.

use gpui::{
    div, px, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window,
};
use gpui_component::button::Button;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::ActiveTheme as _;
use gpui_component::Sizable as _;

use crate::session::{LogKind, Session, SessionEvent};
use crate::theme;

/// Color-coded scrollable solver log view.
pub struct LogView {
    session: Entity<Session>,
    _subscription: Subscription,
}

impl LogView {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.subscribe(&session, |_, _, event: &SessionEvent, cx| {
            if matches!(event, SessionEvent::LogChanged) {
                cx.notify();
            }
        });
        Self { session, _subscription: subscription }
    }
}

impl Render for LogView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let logs = self.session.read(cx).logs();
        let count = logs.len();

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
            .child(div().text_xs().text_color(palette.muted).child(format!("{count} log entries")))
            .child(div().debug_selector(|| "btn-clear-log".into()).child(
                Button::new("clear-log").label("Clear Log").xsmall().on_click(cx.listener(|this, _, _, cx| {
                    this.session.update(cx, |s, cx| s.clear_logs(cx));
                })),
            ));

        let lines = logs.iter().map(|entry| {
            let color = match entry.kind {
                LogKind::Info => palette.text,
                LogKind::Iteration => palette.muted,
                LogKind::Converged => palette.good,
                LogKind::Warning => palette.lower,
                LogKind::Error => palette.bad,
            };
            div().text_xs().font_family(mono.clone()).text_color(color).child(entry.text.clone())
        });

        div().flex().flex_col().size_full().gap(px(8.0)).bg(palette.bg).child(header).child(
            div()
                .id("solver-log-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .p(px(10.0))
                .rounded(px(6.0))
                .bg(palette.surface)
                .border_1()
                .border_color(palette.border)
                .child(div().flex().flex_col().gap(px(2.0)).children(lines)),
        )
    }
}
