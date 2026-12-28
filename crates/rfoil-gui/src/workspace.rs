//! Main workstation window shell coordinating sidebar panels, plot views, actions and status bar.

use std::path::PathBuf;

use gpui::{
    div, px, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::resizable::{h_resizable, resizable_panel};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{ActiveTheme as _, Sizable as _, ThemeMode, WindowExt as _};

use crate::actions::{
    OpenAirfoil, Quit, ResetBoundaryLayer, ResetPlotViews, RunSequence, SaveAirfoil, SelectTab1, SelectTab2,
    SelectTab3, SelectTab4, SelectTab5, ShowAbout, SolvePoint, StopSolve, ToggleSidebar, ToggleTheme,
};
use crate::panels::{AirfoilPanel, AnalysisPanel, ConditionsPanel};
use crate::polar::format_compact;
use crate::session::{Session, SessionEvent};
use crate::theme;
use crate::views::{BoundaryLayerView, GeometryView, LogView, PolarView, PressureView};

/// Active main tab of the workstation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorkspaceTab {
    #[default]
    Pressure,
    BoundaryLayer,
    Polars,
    Geometry,
    Log,
}

impl WorkspaceTab {
    pub const ALL: [Self; 5] = [Self::Pressure, Self::BoundaryLayer, Self::Polars, Self::Geometry, Self::Log];

    pub fn label(self) -> &'static str {
        match self {
            Self::Pressure => "Pressure",
            Self::BoundaryLayer => "Boundary layer",
            Self::Polars => "Polars",
            Self::Geometry => "Geometry",
            Self::Log => "Log",
        }
    }

    pub fn debug_id(self) -> &'static str {
        match self {
            Self::Pressure => "tab-pressure",
            Self::BoundaryLayer => "tab-bl",
            Self::Polars => "tab-polars",
            Self::Geometry => "tab-geometry",
            Self::Log => "tab-log",
        }
    }
}

/// Top-level GPUI view composing the entire rfoil workstation.
pub struct MainWorkspace {
    session: Entity<Session>,
    airfoil_panel: Entity<AirfoilPanel>,
    conditions_panel: Entity<ConditionsPanel>,
    analysis_panel: Entity<AnalysisPanel>,
    pressure_view: Entity<PressureView>,
    bl_view: Entity<BoundaryLayerView>,
    polar_view: Entity<PolarView>,
    geometry_view: Entity<GeometryView>,
    log_view: Entity<LogView>,
    active_tab: WorkspaceTab,
    sidebar_open: bool,
    focus_handle: FocusHandle,
    _subscription: Subscription,
}

impl MainWorkspace {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let airfoil_panel = cx.new(|cx| AirfoilPanel::new(session.clone(), window, cx));
        let conditions_panel = cx.new(|cx| ConditionsPanel::new(session.clone(), window, cx));
        let analysis_panel = cx.new(|cx| AnalysisPanel::new(session.clone(), window, cx));

        let pressure_view = cx.new(|cx| PressureView::new(session.clone(), cx));
        let bl_view = cx.new(|cx| BoundaryLayerView::new(session.clone(), cx));
        let polar_view = cx.new(|cx| PolarView::new(session.clone(), cx));
        let geometry_view = cx.new(|cx| GeometryView::new(session.clone(), cx));
        let log_view = cx.new(|cx| LogView::new(session.clone(), cx));

        let subscription = cx.subscribe(&session, |_, _, event: &SessionEvent, cx| match event {
            SessionEvent::AirfoilChanged
            | SessionEvent::SettingsChanged
            | SessionEvent::BusyChanged(_)
            | SessionEvent::LogChanged
            | SessionEvent::Solved
            | SessionEvent::PolarsChanged => cx.notify(),
        });

        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        Self {
            session,
            airfoil_panel,
            conditions_panel,
            analysis_panel,
            pressure_view,
            bl_view,
            polar_view,
            geometry_view,
            log_view,
            active_tab: WorkspaceTab::Pressure,
            sidebar_open: true,
            focus_handle,
            _subscription: subscription,
        }
    }

    pub fn active_tab(&self) -> WorkspaceTab {
        self.active_tab
    }

    pub fn sidebar_open(&self) -> bool {
        self.sidebar_open
    }

    pub fn session(&self) -> &Entity<Session> {
        &self.session
    }

    pub fn airfoil_panel(&self) -> &Entity<AirfoilPanel> {
        &self.airfoil_panel
    }

    pub fn conditions_panel(&self) -> &Entity<ConditionsPanel> {
        &self.conditions_panel
    }

    pub fn analysis_panel(&self) -> &Entity<AnalysisPanel> {
        &self.analysis_panel
    }

    pub fn pressure_view(&self) -> &Entity<PressureView> {
        &self.pressure_view
    }

    pub fn bl_view(&self) -> &Entity<BoundaryLayerView> {
        &self.bl_view
    }

    pub fn polar_view(&self) -> &Entity<PolarView> {
        &self.polar_view
    }

    pub fn geometry_view(&self) -> &Entity<GeometryView> {
        &self.geometry_view
    }

    pub fn set_tab(&mut self, tab: WorkspaceTab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        cx.notify();
    }

    fn on_open_airfoil(&mut self, _: &OpenAirfoil, _window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open airfoil coordinates".into()),
        });
        let session = self.session.clone();
        cx.spawn(async move |_, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = session.update(cx, |s, cx| s.load_file(&path, cx));
                }
            }
        })
        .detach();
    }

    fn on_save_airfoil(&mut self, _: &SaveAirfoil, _window: &mut Window, cx: &mut Context<Self>) {
        let suggested = format!("{}.dat", self.session.read(cx).airfoil().name.replace(' ', "_"));
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let receiver = cx.prompt_for_new_path(&cwd, Some(&suggested));
        let session = self.session.clone();
        cx.spawn(async move |_, cx| {
            if let Ok(Ok(Some(path))) = receiver.await {
                let _ = session.update(cx, |s, cx| s.save_airfoil(&path, cx));
            }
        })
        .detach();
    }

    fn on_quit(&mut self, _: &Quit, _window: &mut Window, cx: &mut Context<Self>) {
        cx.quit();
    }

    fn on_solve_point(&mut self, _: &SolvePoint, _window: &mut Window, cx: &mut Context<Self>) {
        self.analysis_panel.update(cx, |panel, cx| panel.trigger_solve_point(cx));
    }

    fn on_run_sequence(&mut self, _: &RunSequence, _window: &mut Window, cx: &mut Context<Self>) {
        self.analysis_panel.update(cx, |panel, cx| panel.trigger_run_sequence(cx));
    }

    fn on_stop(&mut self, _: &StopSolve, _window: &mut Window, cx: &mut Context<Self>) {
        self.session.update(cx, |s, _| s.stop());
    }

    fn on_reset_bl(&mut self, _: &ResetBoundaryLayer, _window: &mut Window, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| s.reset_boundary_layer(cx));
    }

    fn on_toggle_theme(&mut self, _: &ToggleTheme, window: &mut Window, cx: &mut Context<Self>) {
        let next = if cx.theme().mode.is_dark() { ThemeMode::Light } else { ThemeMode::Dark };
        theme::apply_mode(next, Some(window), cx);
        self.pressure_view.update(cx, |v, cx| v.refresh_theme(cx));
        self.bl_view.update(cx, |v, cx| v.refresh_theme(cx));
        self.polar_view.update(cx, |v, cx| v.refresh_theme(cx));
        self.geometry_view.update(cx, |v, cx| v.refresh_theme(cx));
        cx.notify();
    }

    fn on_toggle_sidebar(&mut self, _: &ToggleSidebar, _window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
    }

    fn on_reset_plots(&mut self, _: &ResetPlotViews, _window: &mut Window, cx: &mut Context<Self>) {
        self.pressure_view.update(cx, |v, cx| v.reset_views(cx));
        self.bl_view.update(cx, |v, cx| v.reset_view(cx));
        self.polar_view.update(cx, |v, cx| v.reset_views(cx));
        self.geometry_view.update(cx, |v, cx| v.reset_view(cx));
    }

    fn on_show_about(&mut self, _: &ShowAbout, window: &mut Window, cx: &mut Context<Self>) {
        window.open_dialog(cx, |dialog, _, cx| {
            let p = theme::palette(cx);
            dialog.title(format!("About rfoil {}", env!("CARGO_PKG_VERSION"))).centered().child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .text_sm()
                    .text_color(p.text)
                    .child("Viscous/inviscid airfoil analysis workstation built with Rust and GPUI.")
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.muted)
                            .child("The solver follows Mark Drela's coupled integral boundary-layer and linear-vorticity panel formulation."),
                    )
                    .child(div().text_xs().text_color(p.muted).child("Licensed under the GNU GPL v2 or later.")),
            )
        });
    }
}

impl Focusable for MainWorkspace {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for MainWorkspace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let is_dark = cx.theme().mode.is_dark();
        let (airfoil_name, status_text, busy, flow_summary) = {
            let s = self.session.read(cx);
            let st = s.settings();
            let flow = if st.is_viscous() {
                format!("Re {}  ·  M {:.2}  ·  Ncrit {:.1}", format_compact(st.reynolds), st.mach, st.ncrit)
            } else {
                format!("Inviscid  ·  M {:.2}", st.mach)
            };
            (s.airfoil().name.clone(), s.status().clone(), s.busy(), flow)
        };

        let active_tab = self.active_tab;
        let tabs = div().flex().items_center().gap(px(2.0)).children(WorkspaceTab::ALL.into_iter().map(|tab| {
            let selected = tab == active_tab;
            let debug_id = tab.debug_id();
            div()
                .id(debug_id)
                .debug_selector(move || debug_id.into())
                .px(px(12.0))
                .py(px(6.0))
                .cursor_pointer()
                .border_b_2()
                .border_color(if selected { palette.accent } else { gpui::transparent_black() })
                .text_xs()
                .font_weight(if selected { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::NORMAL })
                .text_color(if selected { palette.text } else { palette.muted })
                .hover(|s| s.text_color(palette.text))
                .on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx)))
                .child(tab.label())
        }));

        let top_bar = div()
            .debug_selector(|| "top-bar".into())
            .flex()
            .items_center()
            .justify_between()
            .h(px(44.0))
            .flex_none()
            .px(px(12.0))
            .bg(palette.surface)
            .border_b_1()
            .border_color(palette.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div().debug_selector(|| "btn-toggle-sidebar".into()).child(
                            Button::new("toggle-sidebar")
                                .label(if self.sidebar_open { "Hide Panel" } else { "Show Panel" })
                                .xsmall()
                                .ghost()
                                .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleSidebar), cx)),
                        ),
                    )
                    .child(
                        div().text_sm().font_weight(gpui::FontWeight::BOLD).text_color(palette.accent).child("rfoil"),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(palette.raised)
                            .border_1()
                            .border_color(palette.border)
                            .text_xs()
                            .text_color(palette.text)
                            .child(airfoil_name),
                    )
                    .child(div().w(px(1.0)).h(px(18.0)).bg(palette.border))
                    .child(tabs),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div().debug_selector(|| "btn-open-airfoil".into()).child(
                            Button::new("tb-open")
                                .label("Open")
                                .xsmall()
                                .ghost()
                                .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenAirfoil), cx)),
                        ),
                    )
                    .child(
                        div().debug_selector(|| "btn-save-airfoil".into()).child(
                            Button::new("tb-save")
                                .label("Save")
                                .xsmall()
                                .ghost()
                                .on_click(|_, window, cx| window.dispatch_action(Box::new(SaveAirfoil), cx)),
                        ),
                    )
                    .child(
                        div().debug_selector(|| "btn-reset-views".into()).child(
                            Button::new("tb-reset")
                                .label("Reset Views")
                                .xsmall()
                                .ghost()
                                .on_click(|_, window, cx| window.dispatch_action(Box::new(ResetPlotViews), cx)),
                        ),
                    )
                    .child(
                        div().debug_selector(|| "btn-toggle-theme".into()).child(
                            Button::new("tb-theme")
                                .label(if is_dark { "Light" } else { "Dark" })
                                .xsmall()
                                .ghost()
                                .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleTheme), cx)),
                        ),
                    )
                    .child(
                        div().debug_selector(|| "btn-about".into()).child(
                            Button::new("tb-about")
                                .label("About")
                                .xsmall()
                                .ghost()
                                .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowAbout), cx)),
                        ),
                    ),
            );

        let content_inner = match self.active_tab {
            WorkspaceTab::Pressure => self.pressure_view.clone().into_any_element(),
            WorkspaceTab::BoundaryLayer => self.bl_view.clone().into_any_element(),
            WorkspaceTab::Polars => self.polar_view.clone().into_any_element(),
            WorkspaceTab::Geometry => self.geometry_view.clone().into_any_element(),
            WorkspaceTab::Log => self.log_view.clone().into_any_element(),
        };

        let content_pane = div()
            .debug_selector(|| "content-pane".into())
            .flex_1()
            .min_w_0()
            .min_h_0()
            .size_full()
            .p(px(10.0))
            .bg(palette.bg)
            .child(content_inner);

        let main_area = if self.sidebar_open {
            let sidebar = div()
                .id("sidebar-scroll")
                .debug_selector(|| "sidebar-pane".into())
                .size_full()
                .overflow_y_scrollbar()
                .p(px(10.0))
                .bg(palette.bg)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(self.airfoil_panel.clone())
                        .child(self.conditions_panel.clone())
                        .child(self.analysis_panel.clone()),
                );

            h_resizable("main-split")
                .child(resizable_panel().size(px(340.0)).size_range(px(280.0)..px(460.0)).child(sidebar))
                .child(resizable_panel().child(content_pane))
                .into_any_element()
        } else {
            content_pane.into_any_element()
        };

        let status_bar = div()
            .debug_selector(|| "status-bar".into())
            .flex()
            .items_center()
            .justify_between()
            .h(px(26.0))
            .flex_none()
            .px(px(12.0))
            .bg(palette.surface)
            .border_t_1()
            .border_color(palette.border)
            .text_xs()
            .text_color(palette.muted)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().w(px(7.0)).h(px(7.0)).rounded_full().bg(if busy {
                        palette.lower
                    } else {
                        palette.good
                    }))
                    .child(status_text),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(flow_summary)
                    .child("Ctrl+Enter Solve  ·  Ctrl+Shift+Enter Sweep  ·  Esc Stop"),
            );

        div()
            .id("rfoil-root")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_open_airfoil))
            .on_action(cx.listener(Self::on_save_airfoil))
            .on_action(cx.listener(Self::on_quit))
            .on_action(cx.listener(Self::on_solve_point))
            .on_action(cx.listener(Self::on_run_sequence))
            .on_action(cx.listener(Self::on_stop))
            .on_action(cx.listener(Self::on_reset_bl))
            .on_action(cx.listener(|this, _: &SelectTab1, _, cx| this.set_tab(WorkspaceTab::Pressure, cx)))
            .on_action(cx.listener(|this, _: &SelectTab2, _, cx| this.set_tab(WorkspaceTab::BoundaryLayer, cx)))
            .on_action(cx.listener(|this, _: &SelectTab3, _, cx| this.set_tab(WorkspaceTab::Polars, cx)))
            .on_action(cx.listener(|this, _: &SelectTab4, _, cx| this.set_tab(WorkspaceTab::Geometry, cx)))
            .on_action(cx.listener(|this, _: &SelectTab5, _, cx| this.set_tab(WorkspaceTab::Log, cx)))
            .on_action(cx.listener(Self::on_toggle_theme))
            .on_action(cx.listener(Self::on_toggle_sidebar))
            .on_action(cx.listener(Self::on_reset_plots))
            .on_action(cx.listener(Self::on_show_about))
            .flex()
            .flex_col()
            .size_full()
            .bg(palette.bg)
            .text_color(palette.text)
            .child(top_bar)
            .child(div().flex_1().min_h_0().w_full().child(main_area))
            .child(status_bar)
    }
}
