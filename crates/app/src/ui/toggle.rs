//! On/off switch: 36x20 track, 14px knob. No animation (the app repaints only on change).

use crate::theme::Theme;
use gpui::{div, prelude::*, px, App, ClickEvent, Div, ElementId, Stateful, Window};

pub fn toggle(
    id: impl Into<ElementId>,
    on: bool,
    disabled: bool,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (track, edge, knob) = if on { (t.accent, t.accent, t.on_accent) } else { (gpui::transparent_black(), t.border_strong, t.muted) };
    let (hover_track, hover_edge) = if on { (t.accent_hover, t.accent_hover) } else { (gpui::transparent_black(), t.muted) };
    let el = div()
        .id(id)
        .flex_none()
        .relative()
        .w(px(36.))
        .h(px(20.))
        .rounded(px(10.))
        .border_1()
        .border_color(edge)
        .bg(track)
        .child(
            div()
                .absolute()
                .top(px(2.))
                .when(on, |d| d.right(px(2.)))
                .when(!on, |d| d.left(px(2.)))
                .size(px(14.))
                .rounded(px(7.))
                .bg(knob),
        );
    if disabled {
        el.opacity(0.4)
    } else {
        el.cursor_pointer().hover(move |s| s.bg(hover_track).border_color(hover_edge)).on_click(on_click)
    }
}
