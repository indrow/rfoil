//! Desktop entrypoint for the rfoil GPUI workstation.

// release builds open no console window next to the application on Windows
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use gpui::App;

fn main() {
    let cli_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    gpui_platform::application().run(move |cx: &mut App| {
        rfoil_gui::open_workstation_window(cli_paths, cx);
    });
}
