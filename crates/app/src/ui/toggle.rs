//! On/off control: the game's red checkbox with the gold tick (no switch, as in DE).

use crate::skin;
use crate::theme::Theme;
use gpui::{div, prelude::*, px, App, ClickEvent, Div, ElementId, Stateful, Window};

pub fn toggle(
    id: impl Into<ElementId>,
    on: bool,
    disabled: bool,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let el = div().id(id).group("chk").flex_none().p(px(2.)).child(skin::checkbox_face(t, on, disabled, 24.));
    if disabled {
        el.opacity(0.6)
    } else {
        el.cursor_pointer().on_click(on_click)
    }
}
