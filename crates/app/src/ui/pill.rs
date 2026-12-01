//! Small filled tags and the status dot. No outlines: a tint of the tone colour.

use super::notice::Tone;
use super::tooltip::tip;
use crate::icons::icon;
use crate::theme::{Theme, T_SMALL};
use gpui::{div, prelude::*, px, Div, FontWeight, Hsla};

pub fn pill(text: impl Into<gpui::SharedString>, tone: Tone, t: &Theme) -> Div {
    let (fg, bg) = match tone {
        Tone::Neutral => (t.muted, t.raised),
        Tone::Accent => (t.accent_hover, t.accent_soft),
        Tone::Good => (t.good, t.tint(t.good)),
        Tone::Warn => (t.warn_text, t.sun.opacity(0.24)),
        Tone::Bad => (t.bad, t.tint(t.bad)),
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .h(px(22.))
        .px(px(9.))
        .rounded(px(11.))
        .bg(bg)
        .text_color(fg)
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(text.into())
}

/// 8px status dot.
pub fn dot(color: Hsla) -> Div {
    div().flex_none().size(px(8.)).rounded(px(4.)).bg(color)
}

/// "Online-safe" (quiet) or "Offline only" (warn colour), with a tooltip saying why.
pub fn safety_tag(id: impl Into<gpui::ElementId>, online_safe: bool, t: &Theme) -> gpui::Stateful<Div> {
    let (name, color, text, why) = if online_safe {
        ("shield-check", t.muted, "Online-safe", "Changes only what is drawn or Windows itself. Same simulation, no version difference.")
    } else {
        ("warning", t.warn_text, "Offline only", "Not proven safe for multiplayer. Use it in single-player and replays only.")
    };
    div()
        .id(id)
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.))
        .text_size(px(T_SMALL))
        .text_color(color)
        .whitespace_nowrap()
        .child(icon(name, 14., color))
        .child(text)
        .tooltip(tip(why))
}
