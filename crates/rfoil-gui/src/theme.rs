//! Aerospace workstation color palettes for dark and light themes.

use gpui::{rgb, rgba, App, Hsla, Window};
use gpui_component::{ActiveTheme as _, Theme, ThemeMode};

/// Semantic colors shared across widgets and GPU plot canvases.
#[derive(Clone, Copy, Debug)]
pub struct AeroPalette {
    pub bg: Hsla,
    pub surface: Hsla,
    pub raised: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub upper: Hsla,
    pub lower: Hsla,
    pub inviscid: Hsla,
    pub good: Hsla,
    pub bad: Hsla,
    pub grid: Hsla,
    pub crosshair: Hsla,
    pub series: [Hsla; 8],
}

impl AeroPalette {
    pub fn dark() -> Self {
        Self {
            bg: rgb(0x0d1117).into(),
            surface: rgb(0x131922).into(),
            raised: rgb(0x1b2330).into(),
            border: rgb(0x283244).into(),
            text: rgb(0xe6edf5).into(),
            muted: rgb(0x8a97ab).into(),
            accent: rgb(0x4ea1ff).into(),
            upper: rgb(0x4ea1ff).into(),
            lower: rgb(0xf5a642).into(),
            inviscid: rgb(0x7c889c).into(),
            good: rgb(0x3ec98c).into(),
            bad: rgb(0xff6b6b).into(),
            grid: rgba(0x8fa4c41f).into(),
            crosshair: rgba(0x8fa4c488).into(),
            series: [
                rgb(0x4ea1ff).into(),
                rgb(0xf5a642).into(),
                rgb(0x3ec98c).into(),
                rgb(0xff6b9a).into(),
                rgb(0xb48cff).into(),
                rgb(0x36cfcf).into(),
                rgb(0xe0c341).into(),
                rgb(0xff7f50).into(),
            ],
        }
    }

    pub fn light() -> Self {
        Self {
            bg: rgb(0xf2f4f8).into(),
            surface: rgb(0xffffff).into(),
            raised: rgb(0xe8ecf3).into(),
            border: rgb(0xcfd6e2).into(),
            text: rgb(0x161b24).into(),
            muted: rgb(0x556072).into(),
            accent: rgb(0x1e63d5).into(),
            upper: rgb(0x1e63d5).into(),
            lower: rgb(0xd4761c).into(),
            inviscid: rgb(0x7f8a9c).into(),
            good: rgb(0x189259).into(),
            bad: rgb(0xd13e3e).into(),
            grid: rgba(0x3341551c).into(),
            crosshair: rgba(0x33415577).into(),
            series: [
                rgb(0x1e63d5).into(),
                rgb(0xd4761c).into(),
                rgb(0x189259).into(),
                rgb(0xc93b71).into(),
                rgb(0x6f46d1).into(),
                rgb(0x138f94).into(),
                rgb(0x9c7d0c).into(),
                rgb(0xd45530).into(),
            ],
        }
    }
}

/// Returns the aero palette matching the active `gpui-component` theme mode.
pub fn palette(cx: &App) -> AeroPalette {
    if cx.theme().mode.is_dark() {
        AeroPalette::dark()
    } else {
        AeroPalette::light()
    }
}

/// Switches the application theme mode and aligns core background/border tokens.
pub fn apply_mode(mode: ThemeMode, window: Option<&mut Window>, cx: &mut App) {
    Theme::change(mode, window, cx);
    let p = match mode {
        ThemeMode::Dark => AeroPalette::dark(),
        ThemeMode::Light => AeroPalette::light(),
    };
    // a direct edit of the global theme would miss the tokens that widgets fill their surfaces from
    Theme::update(cx, |theme| {
        theme.background = p.bg;
        theme.foreground = p.text;
        theme.muted = p.raised;
        theme.muted_foreground = p.muted;
        theme.border = p.border;
        theme.accent = p.raised;
        theme.accent_foreground = p.text;
        theme.primary = p.accent;
        theme.primary_foreground = rgb(0xffffff).into();
        theme.primary_hover = p.accent.opacity(0.9);
        theme.primary_active = p.accent.opacity(0.8);
        theme.danger = p.bad;
        theme.success = p.good;
        theme.popover = p.surface;
        theme.popover_foreground = p.text;
        theme.secondary = p.raised;
        theme.secondary_foreground = p.text;
        theme.input = p.border;
        theme.ring = p.accent;
    });
    cx.refresh_windows();
}

/// Returns the repeatable series color for polar `index`.
pub fn polar_color(index: usize, palette: &AeroPalette) -> Hsla {
    palette.series[index % palette.series.len()]
}
