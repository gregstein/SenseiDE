//! Small labels. Impact badges are neutral on purpose; colour is kept for status.

use super::notice::Tone;
use super::tooltip::tip;
use crate::icons::icon;
use crate::theme::{Theme, T_SMALL};
use gpui::{div, prelude::*, px, Div, Hsla};

pub fn pill(text: impl Into<gpui::SharedString>, tone: Tone, t: &Theme) -> Div {
    let (fg, bg, edge) = match tone {
        Tone::Neutral => (t.muted, gpui::black().opacity(0.3), t.border),
        Tone::Accent => (t.accent, t.accent_soft, t.accent.opacity(0.45)),
        Tone::Good => (t.good, t.tint(t.good), t.good.opacity(0.45)),
        Tone::Warn => (t.warn, t.tint(t.warn), t.warn.opacity(0.45)),
        Tone::Bad => (t.bad, t.tint(t.bad), t.bad.opacity(0.45)),
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .h(px(20.))
        .px(px(8.))
        .border_1()
        .border_color(edge)
        .bg(bg)
        .text_color(fg)
        .text_size(px(T_SMALL))
        .line_height(px(16.))
        .whitespace_nowrap()
        .child(text.into())
}

/// 8px status dot.
pub fn dot(color: Hsla) -> Div {
    div().flex_none().size(px(8.)).rounded(px(4.)).bg(color).border_1().border_color(gpui::black().opacity(0.6))
}

/// "Online-safe" (quiet) or "Offline only" (warn colour), with a tooltip saying why.
pub fn safety_tag(id: impl Into<gpui::ElementId>, online_safe: bool, t: &Theme) -> gpui::Stateful<Div> {
    let (name, color, text, why) = if online_safe {
        ("shield-check", t.muted, "Online-safe", "Changes only what is drawn or Windows itself. Same simulation, no version difference.")
    } else {
        ("warning", t.warn, "Offline only", "Not proven safe for multiplayer. Use it in single-player and replays only.")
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
