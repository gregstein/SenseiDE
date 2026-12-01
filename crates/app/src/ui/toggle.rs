//! On/off switch: vermilion track when on, a quiet indigo tint when off.

use crate::theme::Theme;
use gpui::{div, prelude::*, px, App, ClickEvent, ElementId, Stateful, Window};

const W: f32 = 40.;
const H: f32 = 22.;
const KNOB: f32 = 16.;

pub fn toggle(
    id: impl Into<ElementId>,
    on: bool,
    disabled: bool,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<gpui::Div> {
    let track = if on { t.accent } else { t.text.opacity(0.18) };
    let hover = if on { t.accent_hover } else { t.text.opacity(0.28) };
    let pad = (H - KNOB) / 2.;
    let el = div()
        .id(id)
        .relative()
        .flex_none()
        .w(px(W))
        .h(px(H))
        .rounded(px(H / 2.))
        .bg(track)
        .child(div().absolute().top(px(pad)).left(px(if on { W - KNOB - pad } else { pad })).size(px(KNOB)).rounded(px(KNOB / 2.)).bg(gpui::white()));
    if disabled {
        el.opacity(0.45)
    } else {
        el.cursor_pointer().hover(move |s| s.bg(hover)).on_click(on_click)
    }
}
