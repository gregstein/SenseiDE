//! Selection checkbox for list rows (smaller DE checkbox).

use crate::skin;
use crate::theme::Theme;
use gpui::{div, prelude::*, App, ClickEvent, Div, ElementId, Stateful, Window};

pub fn checkbox(
    id: impl Into<ElementId>,
    checked: bool,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div().id(id).group("chk").flex_none().cursor_pointer().child(skin::checkbox_face(t, checked, false, 20.)).on_click(on_click)
}
