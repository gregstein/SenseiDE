//! Inline notices (explanations, warnings) and the transient toast.

use crate::icons::icon;
use crate::theme::{Theme, RADIUS, T_BODY};
use gpui::{div, prelude::*, px, Div, Hsla, SharedString};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Neutral,
    Accent,
    Good,
    Warn,
    Bad,
}

impl Tone {
    pub fn color(self, t: &Theme) -> Hsla {
        match self {
            Tone::Neutral => t.muted,
            Tone::Accent => t.accent,
            Tone::Good => t.good,
            Tone::Warn => t.warn,
            Tone::Bad => t.bad,
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Tone::Good => "check-circle",
            Tone::Warn | Tone::Bad => "warning",
            _ => "info",
        }
    }
}

/// A full-width explanation banner: tinted fill, coloured icon, body text in the normal colour.
pub fn notice(tone: Tone, text: impl Into<SharedString>, t: &Theme) -> Div {
    let c = tone.color(t);
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(12.))
        .px(px(16.))
        .py(px(12.))
        .rounded(px(RADIUS))
        .bg(t.tint(c))
        .border_1()
        .border_color(c.opacity(0.35))
        .text_size(px(T_BODY))
        .line_height(px(20.))
        .text_color(t.text)
        .child(div().pt(px(2.)).child(icon(tone.icon(), 16., c)))
        .child(div().flex_1().min_w(px(0.)).child(text.into()))
}

/// Bottom-right message after an action. The app positions it and drops it after 4 s.
pub fn toast(tone: Tone, text: impl Into<SharedString>, t: &Theme) -> Div {
    let c = tone.color(t);
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.))
        .max_w(px(420.))
        .px(px(16.))
        .py(px(10.))
        .rounded(px(RADIUS))
        .bg(t.surface)
        .border_1()
        .border_color(t.border)
        .shadow(t.popover_shadow())
        .text_size(px(T_BODY))
        .text_color(t.text)
        .child(icon(tone.icon(), 16., c))
        .child(text.into())
}
