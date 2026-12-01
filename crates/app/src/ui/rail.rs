//! Navigation item on the indigo field: icon and label. The open page gets a lighter field,
//! full-strength text and a sunset bar, the colour of the sensei's hat in the logo.

use crate::icons::icon;
use crate::theme::Theme;
use gpui::{div, prelude::*, px, App, ClickEvent, Div, ElementId, FontWeight, Stateful, Window};

pub const H_NAV: f32 = 38.;

pub fn rail_item(
    id: impl Into<ElementId>,
    icon_name: &'static str,
    label: &'static str,
    selected: bool,
    badge: Option<usize>,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let fg = if selected { t.on_field } else { t.on_field_muted };
    let hover_bg = t.field_raised.opacity(0.6);
    let hover_fg = t.on_field;
    div()
        .id(id)
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.))
        .h(px(H_NAV))
        .pl(px(14.))
        .pr(px(10.))
        .rounded(px(6.))
        .text_size(px(14.))
        .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
        .text_color(fg)
        .cursor_pointer()
        .when(selected, |d| d.bg(t.field_raised))
        .when(!selected, |d| d.hover(move |s| s.bg(hover_bg).text_color(hover_fg)))
        .when(selected, |d| d.child(div().absolute().left(px(0.)).top(px(9.)).w(px(3.)).h(px(H_NAV - 18.)).rounded(px(2.)).bg(t.sun)))
        .child(icon(icon_name, 18., if selected { t.sun } else { fg }))
        .child(div().flex_1().min_w(px(0.)).truncate().child(label))
        .when_some(badge.filter(|n| *n > 0), |d, n| {
            d.child(
                div()
                    .flex_none()
                    .h(px(20.))
                    .min_w(px(20.))
                    .px(px(6.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.))
                    .bg(t.on_field.opacity(0.12))
                    .text_size(px(12.))
                    .text_color(t.on_field)
                    .child(n.to_string()),
            )
        })
        .on_click(on_click)
}
