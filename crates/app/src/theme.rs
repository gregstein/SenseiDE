//! Colour and type tokens. The palette is five colours and nothing else:
//!
//! * Seashell `#FFF7F1`: the page ground. Content blocks are white, one tone step up.
//! * Dark indigo `#1A0D3F`: all text, and the whole navigation column as a field.
//! * Vermilion `#DB3801`: the one accent, on actions and on switches that are on.
//! * Sunset `#F4AE29`: the sensei's hat in the logo; marks the open page and "high impact".
//! * Purple `#6C00DB` is part of the brand but is kept out of the UI on purpose.
//!
//! Surfaces are told apart by tone, never by hairlines or shadows. Only things that float
//! (toast, tooltip, dialog) get a shadow. One type family (Segoe UI), three working sizes.

use crate::skin::Skin;
use gpui::{rgb, App, BoxShadow, Global, Hsla};

#[derive(Clone, Copy)]
pub struct Theme {
    pub skin: Skin,
    /// Page ground (seashell).
    pub base: Hsla,
    /// Content blocks on the ground (white).
    pub surface: Hsla,
    /// Hover fills and table heads on a block.
    pub raised: Hsla,
    /// Form-field edges only (inputs, checkboxes).
    pub border: Hsla,
    pub border_strong: Hsla,
    /// Body text (indigo).
    pub text: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    /// Vermilion: actions and "on".
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_soft: Hsla,
    /// Text on vermilion and on the indigo field.
    pub on_accent: Hsla,
    /// Sunset: the open page, high-impact tags.
    pub sun: Hsla,
    /// The navigation field (indigo) and its states.
    pub field: Hsla,
    pub field_raised: Hsla,
    pub on_field: Hsla,
    pub on_field_muted: Hsla,
    pub good: Hsla,
    pub warn: Hsla,
    /// Warn colour dark enough for text on seashell.
    pub warn_text: Hsla,
    pub bad: Hsla,
    pub font: &'static str,
    /// Display face for page titles (Segoe UI Variable Display on Windows 11).
    pub title_font: &'static str,
    pub mono: &'static str,
}

impl Global for Theme {}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

pub const INK: u32 = 0x1A0D3F;
pub const SEASHELL: u32 = 0xFFF7F1;
pub const VERMILION: u32 = 0xDB3801;
pub const SUNSET: u32 = 0xF4AE29;

/// Type steps (px): small, body, row title, page title.
pub const T_SMALL: f32 = 13.0;
pub const T_BODY: f32 = 14.0;
pub const T_TITLE: f32 = 15.0;
pub const T_HEAD: f32 = 30.0;
/// Corner radius of blocks and fields. Buttons and switches are fully round.
pub const RADIUS: f32 = 6.0;
/// Control heights.
pub const H_BTN: f32 = 36.0;
pub const H_ICON_BTN: f32 = 28.0;
/// Top strip height and navigation column width.
pub const H_TITLEBAR: f32 = 36.0;
pub const W_RAIL: f32 = 216.0;

impl Theme {
    pub fn new(skin: Skin, mono: &'static str) -> Self {
        let ink = c(INK);
        Self {
            skin,
            base: c(SEASHELL),
            surface: c(0xFFFFFF),
            raised: ink.opacity(0.05),
            border: ink.opacity(0.16),
            border_strong: ink.opacity(0.32),
            text: ink,
            muted: c(0x5C5274),
            faint: c(0x8E87A2),
            accent: c(VERMILION),
            accent_hover: c(0xB92F00),
            accent_soft: c(VERMILION).opacity(0.10),
            on_accent: c(SEASHELL),
            sun: c(SUNSET),
            field: ink,
            field_raised: c(0x2D2156),
            on_field: c(SEASHELL),
            on_field_muted: c(SEASHELL).opacity(0.62),
            good: c(0x1E7A4C),
            warn: c(0x8A5200),
            warn_text: c(0x8A5200),
            bad: c(0xB42318),
            font: skin.body,
            title_font: skin.title,
            mono,
        }
    }

    pub fn with_skin(&self, skin: Skin) -> Self {
        Self::new(skin, self.mono)
    }

    /// Tinted background for a status colour (notices, tags).
    pub fn tint(&self, color: Hsla) -> Hsla {
        color.opacity(0.12)
    }

    /// Shadow under things that float: toasts, tooltips, dialogs.
    pub fn popover_shadow(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: c(INK).opacity(0.22),
            offset: gpui::point(gpui::px(0.), gpui::px(8.)),
            blur_radius: gpui::px(24.),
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
