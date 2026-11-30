//! Cards, list cards and headings.

use crate::theme::{Theme, RADIUS, T_BODY, T_HEAD, T_SMALL};
use gpui::{div, prelude::*, px, AnyElement, Div, FontWeight, SharedString};

/// Padded surface panel.
pub fn card(t: &Theme) -> Div {
    div().flex().flex_col().p(px(16.)).rounded(px(RADIUS)).bg(t.surface).border_1().border_color(t.border)
}

/// Surface panel holding [`super::Row`]s; the rows draw their own separators.
pub fn list_card(t: &Theme, rows: Vec<AnyElement>) -> Div {
    div().flex().flex_col().rounded(px(RADIUS)).bg(t.surface).border_1().border_color(t.border).overflow_hidden().children(rows)
}

/// Group heading above a list card: label, optional count/aside on the right.
pub fn section_label(text: impl Into<SharedString>, aside: Option<SharedString>, t: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_end()
        .justify_between()
        .pt(px(8.))
        .pb(px(8.))
        .child(div().text_size(px(T_SMALL)).font_weight(FontWeight::SEMIBOLD).text_color(t.muted).child(text.into()))
        .when_some(aside, |d, a| d.child(div().text_size(px(T_SMALL)).text_color(t.faint).child(a)))
}

/// Page title + one-line explanation, with optional actions on the right.
pub fn page_header(title: &'static str, subtitle: impl Into<SharedString>, actions: Option<AnyElement>, t: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_end()
        .justify_between()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .flex_1()
                .min_w(px(0.))
                .child(div().text_size(px(T_HEAD)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).text_color(t.text).child(title))
                .child(div().text_size(px(T_BODY)).line_height(px(20.)).text_color(t.muted).child(subtitle.into())),
        )
        .when_some(actions, |d, a| d.child(div().flex_none().child(a)))
}
