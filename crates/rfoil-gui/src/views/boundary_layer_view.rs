//! Boundary-layer distribution view along upper/lower surfaces and wake.

use gpui::{
    div, px, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window,
};
use gpui_component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_component::Sizable as _;
use rfoil_core::analysis::BoundaryLayerSide;

use crate::plot_engine::{LegendCorner, PlotModel, PlotSeries, PlotView, RefAxis, ReferenceLine};
use crate::session::{Session, SessionEvent};
use crate::theme;

/// Selectable boundary-layer distribution quantity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlQuantity {
    #[default]
    EdgeVelocity,
    DisplacementThickness,
    MomentumThickness,
    ShapeFactor,
    SkinFriction,
    Amplification,
    ShearStress,
}

impl BlQuantity {
    pub const ALL: [Self; 7] = [
        Self::EdgeVelocity,
        Self::DisplacementThickness,
        Self::MomentumThickness,
        Self::ShapeFactor,
        Self::SkinFriction,
        Self::Amplification,
        Self::ShearStress,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::EdgeVelocity => "Edge velocity",
            Self::DisplacementThickness => "δ* thickness",
            Self::MomentumThickness => "θ thickness",
            Self::ShapeFactor => "Shape H",
            Self::SkinFriction => "Cf friction",
            Self::Amplification => "Amplification N",
            Self::ShearStress => "Shear √Cτ",
        }
    }

    pub fn axis_label(self) -> &'static str {
        match self {
            Self::EdgeVelocity => "Ue / V∞",
            Self::DisplacementThickness => "δ* / c",
            Self::MomentumThickness => "θ / c",
            Self::ShapeFactor => "H = δ*/θ",
            Self::SkinFriction => "Cf",
            Self::Amplification => "N",
            Self::ShearStress => "√Cτ",
        }
    }

    pub fn debug_id(self) -> &'static str {
        match self {
            Self::EdgeVelocity => "bl-qty-ue",
            Self::DisplacementThickness => "bl-qty-dstar",
            Self::MomentumThickness => "bl-qty-theta",
            Self::ShapeFactor => "bl-qty-h",
            Self::SkinFriction => "bl-qty-cf",
            Self::Amplification => "bl-qty-n",
            Self::ShearStress => "bl-qty-ctau",
        }
    }

    pub fn in_wake(self) -> bool {
        !matches!(self, Self::SkinFriction | Self::Amplification)
    }

    pub fn sparse(self) -> bool {
        matches!(self, Self::Amplification | Self::ShearStress)
    }

    fn values(self, side: &BoundaryLayerSide) -> Vec<f64> {
        let raw = match self {
            Self::EdgeVelocity => &side.ue,
            Self::DisplacementThickness => &side.dstar,
            Self::MomentumThickness => &side.theta,
            Self::ShapeFactor => &side.h,
            Self::SkinFriction => &side.cf,
            Self::Amplification => &side.n,
            Self::ShearStress => &side.ctau,
        };
        if self.sparse() {
            raw.iter().map(|&v| if v == 0.0 { f64::NAN } else { v }).collect()
        } else {
            raw.clone()
        }
    }
}

/// Interactive boundary-layer curve plot with pill selectors for all 7 quantities.
pub struct BoundaryLayerView {
    session: Entity<Session>,
    quantity: BlQuantity,
    plot: Entity<PlotView>,
    _subscription: Subscription,
}

impl BoundaryLayerView {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let plot = cx.new(|cx| PlotView::new("bl-plot", "plot-bl", None, None, cx));
        let subscription = cx.subscribe(&session, |this, _, event: &SessionEvent, cx| match event {
            SessionEvent::Solved | SessionEvent::AirfoilChanged => this.rebuild(cx),
            _ => {}
        });
        let mut view = Self { session, quantity: BlQuantity::EdgeVelocity, plot, _subscription: subscription };
        view.rebuild(cx);
        view
    }

    pub fn quantity(&self) -> BlQuantity {
        self.quantity
    }

    pub fn plot(&self) -> &Entity<PlotView> {
        &self.plot
    }

    pub fn set_quantity(&mut self, quantity: BlQuantity, cx: &mut Context<Self>) {
        self.quantity = quantity;
        self.plot.update(cx, |p, cx| p.reset_view(cx));
        self.rebuild(cx);
        cx.notify();
    }

    pub fn reset_view(&mut self, cx: &mut Context<Self>) {
        self.plot.update(cx, |p, cx| p.reset_view(cx));
    }

    pub fn refresh_theme(&mut self, cx: &mut Context<Self>) {
        self.rebuild(cx);
    }

    pub fn rebuild(&mut self, cx: &mut Context<Self>) {
        let palette = theme::palette(cx);
        let bl = self.session.read(cx).last().and_then(|s| s.boundary_layer.clone());

        let mut model = PlotModel {
            x_label: "x/c".into(),
            y_label: self.quantity.axis_label().into(),
            show_grid: true,
            legend: LegendCorner::TopRight,
            ..PlotModel::default()
        };

        if let Some(layer) = bl {
            let top = &layer.top;
            let bottom = &layer.bottom;
            let top_end = (top.te + 1).min(top.x.len());
            let bot_end = (bottom.te + 1).min(bottom.x.len());

            let top_vals = self.quantity.values(top);
            let bot_vals = self.quantity.values(bottom);

            model.series.push(
                PlotSeries::line(top.x[..top_end].to_vec(), top_vals[..top_end].to_vec(), palette.upper, 2.0)
                    .with_label("upper"),
            );
            model.series.push(
                PlotSeries::line(bottom.x[..bot_end].to_vec(), bot_vals[..bot_end].to_vec(), palette.lower, 2.0)
                    .with_label("lower"),
            );

            if self.quantity.in_wake() && bottom.te < bottom.x.len() {
                model.series.push(
                    PlotSeries::line(
                        bottom.x[bottom.te..].to_vec(),
                        bot_vals[bottom.te..].to_vec(),
                        palette.lower,
                        1.4,
                    )
                    .dashed()
                    .with_label("wake"),
                );
            }

            let te_x = top.x.get(top.te).copied().unwrap_or(1.0).max(bottom.x.get(bottom.te).copied().unwrap_or(1.0));
            model.reference_lines.push(ReferenceLine {
                axis: RefAxis::Vertical,
                value: te_x,
                color: palette.border,
                dashed: true,
                label: Some("TE".into()),
            });
        } else {
            model.empty_hint = Some("Run a viscous analysis to see boundary-layer data".into());
        }

        self.plot.update(cx, |p, cx| p.set_model(model, cx));
    }
}

impl Render for BoundaryLayerView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let current = self.quantity;

        let selector_bar =
            div().flex().flex_wrap().items_center().gap(px(4.0)).children(BlQuantity::ALL.into_iter().map(|qty| {
                let selector = qty.debug_id();
                div().debug_selector(move || selector.into()).child(
                    Button::new(format!("btn-bl-{selector}"))
                        .label(qty.label())
                        .xsmall()
                        .with_variant(if qty == current { ButtonVariant::Primary } else { ButtonVariant::Secondary })
                        .on_click(cx.listener(move |this, _, _, cx| this.set_quantity(qty, cx))),
                )
            }));

        div()
            .flex()
            .flex_col()
            .size_full()
            .gap(px(8.0))
            .bg(palette.bg)
            .child(
                div()
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .bg(palette.surface)
                    .border_1()
                    .border_color(palette.border)
                    .child(selector_bar),
            )
            .child(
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
