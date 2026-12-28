//! Sidebar control panels for geometry, flow conditions and analysis execution.

mod airfoil_panel;
mod analysis_panel;
mod conditions_panel;

pub use airfoil_panel::AirfoilPanel;
pub use analysis_panel::AnalysisPanel;
pub use conditions_panel::ConditionsPanel;

use gpui::{div, px, AnyElement, IntoElement, ParentElement as _, SharedString, Styled as _};

use crate::theme::AeroPalette;

/// Styled rounded card used across the left workstation sidebar.
pub(crate) fn card(
    title: &str,
    badge: Option<SharedString>,
    palette: &AeroPalette,
    body: Vec<AnyElement>,
) -> impl IntoElement {
    let mut header =
        div().flex().items_center().justify_between().pb(px(6.0)).border_b_1().border_color(palette.border).child(
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(palette.muted)
                .child(title.to_uppercase()),
        );
    if let Some(badge) = badge {
        header = header.child(
            div()
                .px(px(6.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(palette.raised)
                .border_1()
                .border_color(palette.border)
                .text_xs()
                .text_color(palette.text)
                .child(badge),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(12.0))
        .rounded(px(8.0))
        .bg(palette.surface)
        .border_1()
        .border_color(palette.border)
        .child(header)
        .children(body)
}

/// Horizontal form row with a muted label on the left and a control on the right.
pub(crate) fn form_row(label: &str, control: impl IntoElement, palette: &AeroPalette) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(div().w(px(106.0)).flex_none().text_xs().text_color(palette.muted).child(label.to_string()))
        .child(div().flex_1().min_w_0().child(control))
        .into_any_element()
}

/// Parses a finite float within `[lo, hi]`.
pub(crate) fn parse_clamped(text: &str, lo: f64, hi: f64) -> Option<f64> {
    let value: f64 = text.trim().parse().ok()?;
    value.is_finite().then_some(value.clamp(lo, hi))
}
