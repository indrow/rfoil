//! GPUI desktop workstation library for `rfoil`.

pub mod actions;
pub mod panels;
pub mod plot_engine;
pub mod polar;
pub mod session;
pub mod theme;
pub mod views;
pub mod workspace;

use std::path::PathBuf;

use gpui::{
    px, size, App, AppContext as _, Bounds, Entity, TaskExt as _, TitlebarOptions, Window, WindowBounds, WindowOptions,
};
use gpui_component::{Root, ThemeMode};

pub use session::Session;
pub use workspace::{MainWorkspace, WorkspaceTab};

/// Initializes `gpui-component`, applies the default dark aero theme, and binds shortcuts.
pub fn init_app(cx: &mut App) {
    gpui_component::init(cx);
    theme::apply_mode(ThemeMode::Dark, None, cx);
    actions::bind_keys(cx);
}

/// Builds the full workstation wrapped in `gpui_component::Root`.
pub fn build_root(session: Entity<Session>, window: &mut Window, cx: &mut App) -> Entity<Root> {
    let workspace = cx.new(|cx| MainWorkspace::new(session, window, cx));
    cx.new(|cx| Root::new(workspace, window, cx))
}

/// Initializes the app and opens the main rfoil workstation window, loading optional CLI paths.
pub fn open_workstation_window(cli_paths: Vec<PathBuf>, cx: &mut App) {
    init_app(cx);
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();

    let bounds = Bounds::centered(None, size(px(1440.0), px(900.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(960.0), px(640.0))),
        titlebar: Some(TitlebarOptions { title: Some("rfoil".into()), ..Default::default() }),
        focus: true,
        ..Default::default()
    };

    cx.open_window(options, move |window, cx| {
        let session = cx.new(Session::new);
        for path in &cli_paths {
            let _ = session.update(cx, |s, cx| s.load_file(path, cx));
        }
        build_root(session, window, cx)
    })
    .detach_and_log_err(cx);

    cx.activate(true);
}
