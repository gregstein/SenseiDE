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
    /// The tone as a text/icon colour on seashell or white.
    pub fn color(self, t: &Theme) -> Hsla {
        match self {
            Tone::Neutral => t.muted,
            Tone::Accent => t.accent,
            Tone::Good => t.good,
            Tone::Warn => t.warn_text,
            Tone::Bad => t.bad,
        }
    }
    /// The tone as a flat field behind a notice.
    fn field(self, t: &Theme) -> Hsla {
        match self {
            Tone::Neutral => t.raised,
            Tone::Accent => t.accent_soft,
            Tone::Good => t.tint(t.good),
            Tone::Warn => t.sun.opacity(0.22),
            Tone::Bad => t.tint(t.bad),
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

/// A full-width explanation on a flat tint of its tone.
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
        .bg(tone.field(t))
        .text_size(px(T_BODY))
        .line_height(px(20.))
        .text_color(t.text)
        .child(div().pt(px(2.)).child(icon(tone.icon(), 16., c)))
        .child(div().flex_1().min_w(px(0.)).child(text.into()))
}

/// Bottom-right message after an action: an indigo block that floats (it has a shadow).
pub fn toast(tone: Tone, text: impl Into<SharedString>, t: &Theme) -> Div {
    let c = match tone {
        Tone::Good => gpui::rgb(0x6FD39B).into(),
        Tone::Warn => t.sun,
        Tone::Bad => gpui::rgb(0xFF8A7A).into(),
        Tone::Accent => gpui::rgb(0xFF7A4D).into(),
        Tone::Neutral => t.on_field_muted,
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.))
        .max_w(px(460.))
        .px(px(18.))
        .py(px(14.))
        .rounded(px(RADIUS))
        .bg(t.field)
        .shadow(t.popover_shadow())
        .text_size(px(T_BODY))
        .line_height(px(20.))
        .text_color(t.on_field)
        .child(icon(tone.icon(), 18., c))
        .child(div().flex_1().min_w(px(0.)).child(text.into()))
}
