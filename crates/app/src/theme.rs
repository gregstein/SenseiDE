//! SenseiDE's visual tokens. The old app's identity (#007ACC on #EFEFF2) on a calm dark slate
//! by default, light kept as an option. Flat surfaces, 1px borders, 6px radii, an 8px grid.
//! No gradients, no glow; the only shadow is a subtle one on popovers.

use gpui::{rgb, App, BoxShadow, Global, Hsla};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Dark,
    Light,
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub mode: Mode,
    /// Window ground (content area).
    pub base: Hsla,
    /// Cards, title bar, rail.
    pub surface: Hsla,
    /// Hover fills, icon tiles, inputs on a surface.
    pub raised: Hsla,
    pub border: Hsla,
    /// Stronger border for controls (toggle track off, checkbox).
    pub border_strong: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    /// Placeholders, disabled text.
    pub faint: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_pressed: Hsla,
    /// Accent at low alpha, for selected backgrounds and focus fills.
    pub accent_soft: Hsla,
    /// Text on accent fills.
    pub on_accent: Hsla,
    pub good: Hsla,
    pub warn: Hsla,
    pub bad: Hsla,
    /// Fonts resolved at startup (Segoe UI Variable when present).
    pub font: &'static str,
    pub mono: &'static str,
}

impl Global for Theme {}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Type steps (px): small, body, title, page heading.
pub const T_SMALL: f32 = 12.0;
pub const T_BODY: f32 = 13.0;
pub const T_TITLE: f32 = 15.0;
pub const T_HEAD: f32 = 20.0;
/// Corner radius for controls and cards.
pub const RADIUS: f32 = 6.0;
/// Control heights.
pub const H_BTN: f32 = 32.0;
pub const H_ICON_BTN: f32 = 28.0;
/// Title bar height and rail width.
pub const H_TITLEBAR: f32 = 36.0;
pub const W_RAIL: f32 = 200.0;

impl Theme {
    pub fn dark(font: &'static str, mono: &'static str) -> Self {
        Self {
            mode: Mode::Dark,
            base: c(0x15181D),
            surface: c(0x1C2027),
            raised: c(0x232832),
            border: c(0x2E3440),
            border_strong: c(0x414958),
            text: c(0xE6E8EB),
            muted: c(0x8A93A0),
            faint: c(0x5E6673),
            accent: c(0x007ACC),
            accent_hover: c(0x1C8AD6),
            accent_pressed: c(0x0063A6),
            accent_soft: c(0x007ACC).opacity(0.16),
            on_accent: c(0xFFFFFF),
            good: c(0x3FB27F),
            warn: c(0xD9A23A),
            bad: c(0xD9534F),
            font,
            mono,
        }
    }

    pub fn light(font: &'static str, mono: &'static str) -> Self {
        Self {
            mode: Mode::Light,
            base: c(0xEFEFF2),
            surface: c(0xFFFFFF),
            raised: c(0xF4F5F7),
            border: c(0xD9DCE1),
            border_strong: c(0xB9BEC7),
            text: c(0x1B1F24),
            muted: c(0x5F6873),
            faint: c(0x9AA1AB),
            accent: c(0x007ACC),
            accent_hover: c(0x1C8AD6),
            accent_pressed: c(0x0063A6),
            accent_soft: c(0x007ACC).opacity(0.10),
            on_accent: c(0xFFFFFF),
            // Slightly deeper status colours so they read on white.
            good: c(0x2E9A6A),
            warn: c(0xB7831F),
            bad: c(0xC9423E),
            font,
            mono,
        }
    }

    pub fn with_mode(&self, mode: Mode) -> Self {
        match mode {
            Mode::Dark => Self::dark(self.font, self.mono),
            Mode::Light => Self::light(self.font, self.mono),
        }
    }

    /// Tinted background for a status colour (pills, notices).
    pub fn tint(&self, color: Hsla) -> Hsla {
        color.opacity(if self.mode == Mode::Dark { 0.14 } else { 0.10 })
    }

    /// The one shadow in the app: popovers, tooltips and toasts.
    pub fn popover_shadow(&self) -> Vec<BoxShadow> {
        let a = if self.mode == Mode::Dark { 0.40 } else { 0.12 };
        vec![BoxShadow {
            color: gpui::black().opacity(a),
            offset: gpui::point(gpui::px(0.), gpui::px(4.)),
            blur_radius: gpui::px(12.),
            spread_radius: gpui::px(0.),
        }]
    }
}

/// Picks the best installed UI and mono fonts once at startup.
pub fn resolve_fonts(cx: &App) -> (&'static str, &'static str) {
    let names = cx.text_system().all_font_names();
    let has = |n: &str| names.iter().any(|f| f.eq_ignore_ascii_case(n));
    let font = ["Segoe UI Variable Text", "Segoe UI Variable", "Segoe UI"].into_iter().find(|n| has(n)).unwrap_or("Segoe UI");
    let mono = ["Cascadia Mono", "Consolas"].into_iter().find(|n| has(n)).unwrap_or("Consolas");
    (font, mono)
}

pub fn get(cx: &App) -> Theme {
    *cx.global::<Theme>()
}
