//! Blocks, row lists and headings. Blocks are white on the seashell ground: one tone step,
//! no outline, no shadow.

use crate::theme::{Theme, RADIUS, T_BODY, T_HEAD, T_SMALL};
use gpui::{div, prelude::*, px, AnyElement, Div, FontWeight, SharedString};

/// A white block with room inside.
pub fn card(t: &Theme) -> Div {
    div().flex().flex_col().p(px(20.)).bg(t.surface).rounded(px(RADIUS))
}

/// A list of [`super::Row`]s in one white block. Rows are told apart by space, not lines.
pub fn list_card(t: &Theme, rows: Vec<AnyElement>) -> Div {
    div().flex().flex_col().py(px(6.)).bg(t.surface).rounded(px(RADIUS)).overflow_hidden().children(rows)
}

/// Group heading above a block: semibold ink, an optional count on the right.
pub fn section_label(text: impl Into<SharedString>, aside: Option<SharedString>, t: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_end()
        .justify_between()
        .pb(px(10.))
        .child(div().text_size(px(17.)).line_height(px(22.)).font_weight(FontWeight::SEMIBOLD).text_color(t.text).child(text.into()))
        .when_some(aside, |d, a| d.child(div().text_size(px(T_SMALL)).text_color(t.muted).child(a)))
}

/// Page title, one line of explanation, and optional actions on the right.
pub fn page_header(title: &'static str, subtitle: impl Into<SharedString>, actions: Option<AnyElement>, t: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_end()
        .justify_between()
        .gap(px(24.))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(6.))
                .child(
                    div()
                        .font_family(t.title_font)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(T_HEAD))
                        .line_height(px(36.))
                        .text_color(t.text)
                        .child(title),
                )
                .child(div().max_w(px(620.)).text_size(px(T_BODY + 1.)).line_height(px(22.)).text_color(t.muted).child(subtitle.into())),
        )
        .when_some(actions, |d, a| d.child(div().flex_none().flex().flex_row().child(a)))
}
