//! Navigation button: the game's red menu button with a title-font caption. The selected
//! page uses the gold "checked" face with dark text, as the game marks a chosen option.

use crate::skin::{self, Face};
use crate::theme::Theme;
use gpui::{div, prelude::*, px, App, ClickEvent, Div, ElementId, Stateful, Window};

pub const H_NAV: f32 = 40.;

pub fn rail_item(
    id: impl Into<ElementId>,
    _icon_name: &'static str,
    label: &'static str,
    selected: bool,
    badge: Option<usize>,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let fg = if selected { t.on_accent } else { t.cream };
    div()
        .id(id)
        .group("nav")
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .h(px(H_NAV))
        .px(px(14.))
        .font_family(t.title_font)
        .text_size(px(14.))
        .text_color(fg)
        .cursor_pointer()
        .children(skin::button_layers(t, if selected { Face::Checked } else { Face::Primary }, H_NAV, false, "nav"))
        .child(div().relative().pt(px(if t.skin.game() { 2. } else { 0. })).truncate().child(t.skin.caps(label)))
        .when_some(badge.filter(|n| *n > 0), |d, n| {
            d.child(
                div()
                    .absolute()
                    .right(px(12.))
                    .top(px((H_NAV - 18.) / 2.))
                    .h(px(18.))
                    .min_w(px(18.))
                    .px(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui::black().opacity(0.55))
                    .border_1()
                    .border_color(t.accent.opacity(0.7))
                    .font_family(t.font)
                    .text_size(px(12.))
                    .text_color(t.accent)
                    .child(n.to_string()),
            )
        })
        .on_click(on_click)
}
