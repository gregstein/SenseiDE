//! Selection checkbox for list rows. It is a form field, so it keeps an edge while empty.

use crate::icons::icon;
use crate::theme::Theme;
use gpui::{div, prelude::*, px, App, ClickEvent, Div, ElementId, Stateful, Window};

pub fn checkbox(
    id: impl Into<ElementId>,
    checked: bool,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let edge_hover = t.accent;
    div()
        .id(id)
        .flex_none()
        .size(px(18.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .cursor_pointer()
        .when(checked, |d| d.bg(t.accent).child(icon("check", 13., t.on_accent)))
        .when(!checked, |d| d.bg(t.surface).border_2().border_color(t.border_strong).hover(move |s| s.border_color(edge_hover)))
        .on_click(on_click)
}
