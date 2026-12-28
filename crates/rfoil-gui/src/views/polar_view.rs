//! Overlaid 2×2 polar curves, polar visibility manager and data table.

use std::path::PathBuf;

use gpui::{
    div, px, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    PathPromptOptions, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
};
use gpui_component::button::Button;
use gpui_component::checkbox::Checkbox;
use gpui_component::resizable::{h_resizable, resizable_panel};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::ActiveTheme as _;
use gpui_component::{Disableable as _, Sizable as _};
use rfoil_core::OperatingPoint;

use crate::plot_engine::{LinkedAxis, MarkerShape, PlotModel, PlotSeries, PlotView};
use crate::session::{Session, SessionEvent};
use crate::theme::{self, AeroPalette};

const TABLE_HEADERS: [&str; 7] = ["α", "CL", "CD", "CDp", "CM", "Xtr top", "Xtr bot"];

#[derive(Clone, Copy)]
enum PolarAxisField {
    Alpha,
    Cl,
    Cd,
    Cm,
    XtrTop,
}

impl PolarAxisField {
    fn extract(self, p: &OperatingPoint) -> f64 {
        match self {
            Self::Alpha => p.alpha,
            Self::Cl => p.cl,
            Self::Cd => p.cd,
            Self::Cm => p.cm,
            Self::XtrTop => p.xtr_top,
        }
    }
}

/// 2×2 linked polar plots paired with a polar manager and scrollable data table.
pub struct PolarView {
    session: Entity<Session>,
    cl_y_link: Entity<LinkedAxis>,
    alpha_x_link: Entity<LinkedAxis>,
    cd_cl_plot: Entity<PlotView>,
    alpha_cl_plot: Entity<PlotView>,
    alpha_cm_plot: Entity<PlotView>,
    xtr_cl_plot: Entity<PlotView>,
    selected_index: Option<usize>,
    _subscription: Subscription,
}

impl PolarView {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let cl_y_link = cx.new(|_| LinkedAxis::new());
        let alpha_x_link = cx.new(|_| LinkedAxis::new());
        let cd_cl_plot =
            cx.new(|cx| PlotView::new("polar-cd-cl", "plot-polar-cd-cl", None, Some(cl_y_link.clone()), cx));
        let alpha_cl_plot = cx.new(|cx| {
            PlotView::new(
                "polar-alpha-cl",
                "plot-polar-alpha-cl",
                Some(alpha_x_link.clone()),
                Some(cl_y_link.clone()),
                cx,
            )
        });
        let alpha_cm_plot =
            cx.new(|cx| PlotView::new("polar-alpha-cm", "plot-polar-alpha-cm", Some(alpha_x_link.clone()), None, cx));
        let xtr_cl_plot =
            cx.new(|cx| PlotView::new("polar-xtr-cl", "plot-polar-xtr-cl", None, Some(cl_y_link.clone()), cx));

        let subscription = cx.subscribe(&session, |this, _, event: &SessionEvent, cx| match event {
            SessionEvent::PolarsChanged | SessionEvent::Solved => this.sync_from_session(cx),
            _ => {}
        });

        let mut view = Self {
            session,
            cl_y_link,
            alpha_x_link,
            cd_cl_plot,
            alpha_cl_plot,
            alpha_cm_plot,
            xtr_cl_plot,
            selected_index: None,
            _subscription: subscription,
        };
        view.sync_from_session(cx);
        view
    }

    pub fn cd_cl_plot(&self) -> &Entity<PlotView> {
        &self.cd_cl_plot
    }

    pub fn alpha_cl_plot(&self) -> &Entity<PlotView> {
        &self.alpha_cl_plot
    }

    pub fn alpha_cm_plot(&self) -> &Entity<PlotView> {
        &self.alpha_cm_plot
    }

    pub fn xtr_cl_plot(&self) -> &Entity<PlotView> {
        &self.xtr_cl_plot
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.selected_index
    }

    pub fn select_polar(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.session.read(cx).polars().len() {
            self.selected_index = Some(index);
            cx.notify();
        }
    }

    pub fn set_polar_visible(&mut self, index: usize, visible: bool, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| s.set_polar_visible(index, visible, cx));
    }

    pub fn is_polar_visible(&self, index: usize, cx: &gpui::App) -> bool {
        self.session.read(cx).polars().get(index).is_some_and(|p| p.visible)
    }

    pub fn reset_views(&mut self, cx: &mut Context<Self>) {
        self.cd_cl_plot.update(cx, |p, cx| p.reset_view(cx));
        self.alpha_cl_plot.update(cx, |p, cx| p.reset_view(cx));
        self.alpha_cm_plot.update(cx, |p, cx| p.reset_view(cx));
        self.xtr_cl_plot.update(cx, |p, cx| p.reset_view(cx));
    }

    pub fn refresh_theme(&mut self, cx: &mut Context<Self>) {
        self.rebuild_plots(cx);
    }

    pub fn import_polars(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Import polars".into()),
        });
        let session = self.session.clone();
        cx.spawn(async move |_, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                for path in paths {
                    // a failure is logged by the session; the other files are still read
                    let _ = session.update(cx, |s, cx| s.load_polar(&path, cx));
                }
            }
        })
        .detach();
    }

    pub fn export_selected(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.selected_index else {
            return;
        };
        let suggested = match self.session.read(cx).polars().get(idx) {
            Some(p) => format!("{}.txt", p.label().replace(' ', "_")),
            None => return,
        };
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let receiver = cx.prompt_for_new_path(&cwd, Some(&suggested));
        let session = self.session.clone();
        cx.spawn(async move |_, cx| {
            if let Ok(Ok(Some(path))) = receiver.await {
                let _ = session.update(cx, |s, cx| s.save_polar(idx, &path, cx));
            }
        })
        .detach();
    }

    pub fn remove_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(idx) = self.selected_index {
            self.session.update(cx, |s, cx| s.remove_polar(idx, cx));
        }
    }

    fn sync_from_session(&mut self, cx: &mut Context<Self>) {
        let count = self.session.read(cx).polars().len();
        self.selected_index =
            if count == 0 { None } else { Some(self.selected_index.map_or(count - 1, |idx| idx.min(count - 1))) };
        self.rebuild_plots(cx);
        cx.notify();
    }

    fn rebuild_plots(&mut self, cx: &mut Context<Self>) {
        let palette = theme::palette(cx);
        let (polars, current) = {
            let s = self.session.read(cx);
            (s.polars().to_vec(), s.last().map(|sol| sol.point))
        };

        let _ = (&self.cl_y_link, &self.alpha_x_link);

        let build_pane = |x_field: PolarAxisField, y_field: PolarAxisField, x_label: &str, y_label: &str| {
            let mut model = PlotModel {
                x_label: x_label.to_string().into(),
                y_label: y_label.to_string().into(),
                show_grid: true,
                ..PlotModel::default()
            };
            let mut any_points = false;
            for (i, polar) in polars.iter().enumerate() {
                if !polar.visible || polar.is_empty() {
                    continue;
                }
                any_points = true;
                let color = theme::polar_color(i, &palette);
                let x: Vec<f64> = polar.points.iter().map(|p| x_field.extract(p)).collect();
                let y: Vec<f64> = polar.points.iter().map(|p| y_field.extract(p)).collect();
                model
                    .series
                    .push(PlotSeries::line(x, y.clone(), color, 1.8).with_marker(MarkerShape::FilledCircle(2.5)));
                if matches!(x_field, PolarAxisField::XtrTop) {
                    let xb: Vec<f64> = polar.points.iter().map(|p| p.xtr_bottom).collect();
                    model.series.push(PlotSeries::line(xb, y, color, 1.3).dashed());
                }
            }
            if let Some(pt) = current {
                if pt.converged && pt.viscous && any_points {
                    model.series.push(
                        PlotSeries::line(vec![x_field.extract(&pt)], vec![y_field.extract(&pt)], palette.text, 0.0)
                            .no_line()
                            .with_marker(MarkerShape::OpenRing(5.5)),
                    );
                }
            }
            if !any_points {
                model.empty_hint = Some("Solve viscous points or import polars".into());
            }
            model
        };

        let cd_cl = build_pane(PolarAxisField::Cd, PolarAxisField::Cl, "CD", "CL");
        let alpha_cl = build_pane(PolarAxisField::Alpha, PolarAxisField::Cl, "α (deg)", "CL");
        let alpha_cm = build_pane(PolarAxisField::Alpha, PolarAxisField::Cm, "α (deg)", "CM");
        let xtr_cl = build_pane(PolarAxisField::XtrTop, PolarAxisField::Cl, "transition x/c", "CL");

        self.cd_cl_plot.update(cx, |p, cx| p.set_model(cd_cl, cx));
        self.alpha_cl_plot.update(cx, |p, cx| p.set_model(alpha_cl, cx));
        self.alpha_cm_plot.update(cx, |p, cx| p.set_model(alpha_cm, cx));
        self.xtr_cl_plot.update(cx, |p, cx| p.set_model(xtr_cl, cx));
    }

    fn render_polar_list(&self, palette: &AeroPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let polars = self.session.read(cx).polars();
        let selected = self.selected_index;
        let rows: Vec<_> = polars
            .iter()
            .enumerate()
            .map(|(i, polar)| {
                let swatch = theme::polar_color(i, palette);
                let label = polar.label();
                let visible = polar.visible;
                let is_selected = selected == Some(i);
                let count = polar.len();
                let chk_id = format!("polar-vis-{i}");
                let row_id = format!("polar-row-{i}");

                div()
                    .id(("polar-item", i))
                    .debug_selector(move || row_id.clone())
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(6.0))
                    .py(px(4.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .bg(if is_selected { palette.raised } else { palette.surface })
                    .border_1()
                    .border_color(if is_selected { palette.accent } else { palette.border })
                    .on_click(cx.listener(move |this, _, _, cx| this.select_polar(i, cx)))
                    .child(div().debug_selector(move || chk_id.clone()).child(
                        Checkbox::new(("polar-chk", i)).checked(visible).on_change(cx.listener(
                            move |this, checked: &bool, _, cx| {
                                this.set_polar_visible(i, *checked, cx);
                            },
                        )),
                    ))
                    .child(div().w(px(10.0)).h(px(10.0)).rounded(px(2.0)).flex_none().bg(swatch))
                    .child(div().flex_1().min_w_0().truncate().text_xs().text_color(palette.text).child(label))
                    .child(
                        div()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .bg(palette.bg)
                            .text_xs()
                            .text_color(palette.muted)
                            .child(format!("{count}")),
                    )
            })
            .collect();

        let content = if rows.is_empty() {
            div().p(px(10.0)).text_xs().text_color(palette.muted).child("No polars yet.")
        } else {
            div().flex().flex_col().gap(px(4.0)).children(rows)
        };

        div()
            .id("polar-list-scroll")
            .h(px(160.0))
            .overflow_y_scrollbar()
            .p(px(6.0))
            .rounded(px(6.0))
            .bg(palette.surface)
            .border_1()
            .border_color(palette.border)
            .child(content)
    }

    fn render_table(&self, palette: &AeroPalette, cx: &Context<Self>) -> impl IntoElement {
        let mono = cx.theme().mono_font_family.clone();
        let points: Vec<OperatingPoint> = self
            .selected_index
            .and_then(|idx| self.session.read(cx).polars().get(idx))
            .map(|p| p.points.clone())
            .unwrap_or_default();

        let header = div()
            .flex()
            .items_center()
            .px(px(6.0))
            .py(px(5.0))
            .bg(palette.raised)
            .border_b_1()
            .border_color(palette.border)
            .children(TABLE_HEADERS.into_iter().map(|h| {
                div()
                    .flex_1()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(palette.muted)
                    .text_right()
                    .child(h)
            }));

        let body_rows: Vec<_> = points
            .iter()
            .enumerate()
            .map(|(r, p)| {
                let row_bg = if r % 2 == 0 { palette.surface } else { palette.bg };
                let cell = |value: f64, decimals: usize| {
                    if value.is_nan() {
                        "-".to_string()
                    } else {
                        format!("{value:.decimals$}")
                    }
                };
                let cells = [
                    cell(p.alpha, 3),
                    cell(p.cl, 4),
                    cell(p.cd, 5),
                    cell(p.cdp, 5),
                    cell(p.cm, 4),
                    cell(p.xtr_top, 4),
                    cell(p.xtr_bottom, 4),
                ];
                div()
                    .flex()
                    .items_center()
                    .px(px(6.0))
                    .py(px(3.0))
                    .bg(row_bg)
                    .border_b_1()
                    .border_color(palette.grid)
                    .children(cells.into_iter().map(|val| {
                        div()
                            .flex_1()
                            .text_xs()
                            .font_family(mono.clone())
                            .text_color(palette.text)
                            .text_right()
                            .child(val)
                    }))
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .rounded(px(6.0))
            .overflow_hidden()
            .bg(palette.surface)
            .border_1()
            .border_color(palette.border)
            .child(header)
            .child(div().id("polar-table-scroll").flex_1().overflow_y_scrollbar().children(body_rows))
    }
}

impl Render for PolarView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let has_selected = self.selected_index.is_some();
        let has_any = !self.session.read(cx).polars().is_empty();

        let plot_cell = |plot: Entity<PlotView>| {
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .rounded(px(6.0))
                .overflow_hidden()
                .border_1()
                .border_color(palette.border)
                .child(plot)
        };

        let grid = div()
            .flex()
            .flex_col()
            .size_full()
            .gap(px(6.0))
            .pr(px(4.0))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(6.0))
                    .child(plot_cell(self.cd_cl_plot.clone()))
                    .child(plot_cell(self.alpha_cl_plot.clone())),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(6.0))
                    .child(plot_cell(self.alpha_cm_plot.clone()))
                    .child(plot_cell(self.xtr_cl_plot.clone())),
            );

        let actions = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div().flex_1().debug_selector(|| "btn-polar-import".into()).child(
                    Button::new("polar-import")
                        .label("Import…")
                        .small()
                        .w_full()
                        .on_click(cx.listener(|this, _, _, cx| this.import_polars(cx))),
                ),
            )
            .child(
                div().flex_1().debug_selector(|| "btn-polar-export".into()).child(
                    Button::new("polar-export")
                        .label("Export…")
                        .small()
                        .w_full()
                        .disabled(!has_selected)
                        .on_click(cx.listener(|this, _, _, cx| this.export_selected(cx))),
                ),
            )
            .child(
                div().flex_1().debug_selector(|| "btn-polar-remove".into()).child(
                    Button::new("polar-remove")
                        .label("Remove")
                        .small()
                        .w_full()
                        .disabled(!has_selected)
                        .on_click(cx.listener(|this, _, _, cx| this.remove_selected(cx))),
                ),
            )
            .child(div().flex_1().debug_selector(|| "btn-polar-clear".into()).child(
                Button::new("polar-clear").label("Clear all").small().w_full().disabled(!has_any).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.session.update(cx, |s, cx| s.clear_polars(cx));
                    }),
                ),
            ));

        let right_pane = div()
            .flex()
            .flex_col()
            .size_full()
            .pl(px(6.0))
            .gap(px(8.0))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(palette.muted)
                    .child("POLARS (CHECK TO SHOW)"),
            )
            .child(self.render_polar_list(&palette, cx))
            .child(actions)
            .child(self.render_table(&palette, cx));

        h_resizable("polar-split")
            .child(resizable_panel().child(grid))
            .child(resizable_panel().size(px(430.0)).size_range(px(300.0)..px(640.0)).child(right_pane))
    }
}
