//! Global keyboard actions and keybindings for the rfoil workstation.

use gpui::{actions, App, KeyBinding};

actions!(
    rfoil,
    [
        OpenAirfoil,
        SaveAirfoil,
        Quit,
        SolvePoint,
        RunSequence,
        StopSolve,
        ResetBoundaryLayer,
        SelectTab1,
        SelectTab2,
        SelectTab3,
        SelectTab4,
        SelectTab5,
        ToggleTheme,
        ToggleSidebar,
        ResetPlotViews,
        ShowAbout,
    ]
);

/// Registers workstation keyboard shortcuts.
pub fn bind_keys(cx: &mut App) {
    let mac = cx.platform_info().is_mac();
    cx.bind_keys([
        KeyBinding::new(if mac { "cmd-o" } else { "ctrl-o" }, OpenAirfoil, None),
        KeyBinding::new(if mac { "cmd-s" } else { "ctrl-s" }, SaveAirfoil, None),
        KeyBinding::new(if mac { "cmd-q" } else { "ctrl-q" }, Quit, None),
        KeyBinding::new("ctrl-enter", SolvePoint, None),
        KeyBinding::new("cmd-enter", SolvePoint, None),
        KeyBinding::new("ctrl-shift-enter", RunSequence, None),
        KeyBinding::new("cmd-shift-enter", RunSequence, None),
        KeyBinding::new("escape", StopSolve, None),
        KeyBinding::new(if mac { "cmd-1" } else { "ctrl-1" }, SelectTab1, None),
        KeyBinding::new(if mac { "cmd-2" } else { "ctrl-2" }, SelectTab2, None),
        KeyBinding::new(if mac { "cmd-3" } else { "ctrl-3" }, SelectTab3, None),
        KeyBinding::new(if mac { "cmd-4" } else { "ctrl-4" }, SelectTab4, None),
        KeyBinding::new(if mac { "cmd-5" } else { "ctrl-5" }, SelectTab5, None),
        KeyBinding::new(if mac { "cmd-b" } else { "ctrl-b" }, ToggleSidebar, None),
        KeyBinding::new(if mac { "cmd-0" } else { "ctrl-0" }, ResetPlotViews, None),
        KeyBinding::new(if mac { "cmd-shift-t" } else { "ctrl-shift-t" }, ToggleTheme, None),
    ]);
}
