//! Left-rail navigation item. Selected = 3px accent bar, filled icon in accent, raised fill.

use crate::icons::icon;
use crate::theme::{Theme, RADIUS, T_BODY};
use gpui::{div, prelude::*, px, App, ClickEvent, Div, ElementId, Stateful, Window};

pub fn rail_item(
    id: impl Into<ElementId>,
    icon_name: &'static str,
    label: &'static str,
    selected: bool,
    badge: Option<usize>,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let filled = format!("{icon_name}-fill");
    let (raised, text) = (t.raised, t.text);
    div()
        .id(id)
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.))
        .h(px(36.))
        .px(px(12.))
        .rounded(px(RADIUS))
        .text_size(px(T_BODY))
        .cursor_pointer()
        .when(selected, |d| {
            d.bg(t.raised)
                .text_color(t.text)
                .child(div().absolute().left(px(0.)).top(px(9.)).w(px(3.)).h(px(18.)).rounded(px(2.)).bg(t.accent))
                .child(icon(&filled, 18., t.accent))
        })
        .when(!selected, |d| {
            d.group("rail")
                .text_color(t.muted)
                .hover(move |s| s.bg(raised.opacity(0.6)).text_color(text))
                .child(icon(icon_name, 18., t.muted).group_hover("rail", move |s| s.text_color(text)))
        })
        .child(div().flex_1().truncate().child(label))
        .when_some(badge.filter(|n| *n > 0), |d, n| {
            d.child(
                div()
                    .flex_none()
                    .h(px(18.))
                    .min_w(px(18.))
                    .px(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(9.))
                    .bg(t.border)
                    .text_size(px(11.))
                    .text_color(t.text)
                    .child(n.to_string()),
            )
        })
        .on_click(on_click)
}
