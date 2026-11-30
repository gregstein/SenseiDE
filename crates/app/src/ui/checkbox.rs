//! 16px checkbox. Checked = accent fill with a white check.

use crate::icons::icon;
use crate::theme::Theme;
use gpui::{div, prelude::*, px, App, ClickEvent, Div, ElementId, Stateful, Window};

pub fn checkbox(
    id: impl Into<ElementId>,
    checked: bool,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let hover = if checked { t.accent_hover } else { t.muted };
    div()
        .id(id)
        .flex_none()
        .size(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .border_color(if checked { t.accent } else { t.border_strong })
        .bg(if checked { t.accent } else { gpui::transparent_black() })
        .cursor_pointer()
        .hover(move |s| s.border_color(hover))
        .when(checked, |d| d.child(icon("check", 12., t.on_accent)))
        .on_click(on_click)
}
