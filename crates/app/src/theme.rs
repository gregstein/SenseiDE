//! Colour and type tokens, taken from Age of Empires II: DE's own menus: gold titles and
//! rules (#FFCF00 / #FFAE00), cream and light-grey text, dark translucent panels, red
//! buttons. One theme only (the game has no light mode). The art itself lives in
//! [`crate::skin`]; the theme carries the active [`Skin`] so every component can reach it.

use crate::skin::Skin;
use gpui::{rgb, App, BoxShadow, Global, Hsla};

#[derive(Clone, Copy)]
pub struct Theme {
    pub skin: Skin,
    /// Window ground behind everything (template skin).
    pub base: Hsla,
    /// Inset boxes on a panel (cards, readouts, inputs).
    pub surface: Hsla,
    /// Hover fills.
    pub raised: Hsla,
    /// Gold hairlines.
    pub border: Hsla,
    pub border_strong: Hsla,
    /// Body text.
    pub text: Hsla,
    /// Titles and button labels.
    pub cream: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    /// Gold: page titles, selected states, accents.
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_soft: Hsla,
    /// Text on gold.
    pub on_accent: Hsla,
    pub good: Hsla,
    pub warn: Hsla,
    pub bad: Hsla,
    /// Body font (Times New Roman).
    pub font: &'static str,
    /// Titles, buttons and navigation (Trajan Pro or Palatino Linotype).
    pub title_font: &'static str,
    pub mono: &'static str,
}

impl Global for Theme {}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Type steps (px): small, body, row title, page heading. Times runs small, so body is 14.
pub const T_SMALL: f32 = 13.0;
pub const T_BODY: f32 = 14.0;
pub const T_TITLE: f32 = 15.0;
pub const T_HEAD: f32 = 26.0;
/// Corners are square in DE; kept as a token for inputs.
pub const RADIUS: f32 = 0.0;
/// Control heights.
pub const H_BTN: f32 = 34.0;
pub const H_ICON_BTN: f32 = 26.0;
/// Title bar height and navigation column width.
pub const H_TITLEBAR: f32 = 32.0;
pub const W_RAIL: f32 = 214.0;

impl Theme {
    pub fn new(skin: Skin, mono: &'static str) -> Self {
        Self {
            skin,
            base: c(0x15120E),
            surface: gpui::black().opacity(0.38),
            raised: c(0xFFD27A).opacity(0.07),
            border: c(0xC9A13B).opacity(0.32),
            border_strong: c(0xC9A13B).opacity(0.65),
            text: c(0xE4DDCD),
            cream: c(0xF2E6C9),
            muted: c(0xB0A792),
            faint: c(0x7D7466),
            accent: c(0xFFC21A),
            accent_hover: c(0xFFD54F),
            accent_soft: c(0xFFAE00).opacity(0.14),
            on_accent: c(0x2B1A00),
            good: c(0x9BC45C),
            warn: c(0xFA9700),
            bad: c(0xE5533D),
            font: skin.body,
            title_font: skin.title,
            mono,
        }
    }

    pub fn with_skin(&self, skin: Skin) -> Self {
        Self::new(skin, self.mono)
    }

    /// Tinted background for a status colour (notices).
    pub fn tint(&self, color: Hsla) -> Hsla {
        color.opacity(0.10)
    }

    /// Shadow under toasts and tooltips.
    pub fn popover_shadow(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: gpui::black().opacity(0.55),
            offset: gpui::point(gpui::px(0.), gpui::px(4.)),
            blur_radius: gpui::px(14.),
            spread_radius: gpui::px(0.),
        }]
    }
}

pub fn resolve_mono(cx: &App) -> &'static str {
    let names = cx.text_system().all_font_names();
    ["Cascadia Mono", "Consolas"].into_iter().find(|n| names.iter().any(|f| f.eq_ignore_ascii_case(n))).unwrap_or("Consolas")
}

pub fn get(cx: &App) -> Theme {
    *cx.global::<Theme>()
}
