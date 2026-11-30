//! Inline notices (explanations, warnings) and the transient toast.

use crate::icons::icon;
use crate::skin;
use crate::theme::{Theme, T_BODY};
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

/// A full-width explanation: dark inset, a bar and icon in the tone colour, body text.
pub fn notice(tone: Tone, text: impl Into<SharedString>, t: &Theme) -> Div {
    let c = tone.color(t);
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(12.))
        .pl(px(14.))
        .pr(px(16.))
        .py(px(10.))
        .bg(gpui::black().opacity(0.42))
        .border_l_3()
        .border_color(c.opacity(0.85))
        .text_size(px(T_BODY + 1.))
        .line_height(px(20.))
        .text_color(t.text)
        .child(div().pt(px(2.)).child(icon(tone.icon(), 16., c)))
        .child(div().flex_1().min_w(px(0.)).child(text.into()))
}

/// Bottom-right message after an action, in the game's dialog frame. The app positions it
/// and drops it after a few seconds.
pub fn toast(tone: Tone, text: impl Into<SharedString>, t: &Theme) -> Div {
    let c = tone.color(t);
    div()
        .relative()
        .max_w(px(460.))
        .min_h(px(60.))
        .shadow(t.popover_shadow())
        .child(skin::dialog_layer(t, 22.))
        .child(
            div()
                .relative()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.))
                .min_h(px(60.))
                .px(px(26.))
                .py(px(16.))
                .text_size(px(T_BODY + 1.))
                .text_color(t.text)
                .child(icon(tone.icon(), 18., c))
                .child(text.into()),
        )
}
