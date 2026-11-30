//! Inset boxes, row lists and headings.

use crate::skin;
use crate::theme::{Theme, T_BODY, T_HEAD, T_SMALL};
use gpui::{div, prelude::*, px, AnyElement, Div, SharedString};

/// Inset box on the panel: darker fill, gold hairline, square corners.
pub fn card(t: &Theme) -> Div {
    div().flex().flex_col().p(px(16.)).bg(t.surface).border_1().border_color(t.border)
}

/// A list of [`super::Row`]s. No box: rows are divided by the game's thin separators.
pub fn list_card(_t: &Theme, rows: Vec<AnyElement>) -> Div {
    div().flex().flex_col().children(rows)
}

/// Group heading: gold title-font label, optional count on the right, gold rule below.
pub fn section_label(text: impl Into<SharedString>, aside: Option<SharedString>, t: &Theme) -> Div {
    let text: SharedString = text.into();
    div()
        .flex()
        .flex_col()
        .pt(px(4.))
        .child(
            div()
                .flex()
                .flex_row()
                .items_end()
                .justify_between()
                .child(div().font_family(t.title_font).text_size(px(14.)).text_color(t.accent).child(t.skin.caps(&text)))
                .when_some(aside, |d, a| d.child(div().text_size(px(T_SMALL)).text_color(t.muted).child(a))),
        )
        .child(skin::rule(t))
}

/// Page title (gold, title font) with the crossed-swords ornament, a one-line explanation,
/// optional actions below it, and the page's framed sketch on the right (game art).
pub fn page_header(title: &'static str, subtitle: impl Into<SharedString>, actions: Option<AnyElement>, t: &Theme) -> Div {
    let title_text = if t.skin.game() { title.to_string() } else { t.skin.caps(title) };
    div()
        .flex()
        .flex_row()
        .items_start()
        .justify_between()
        .gap(px(20.))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .child(div().font_family(t.title_font).text_size(px(T_HEAD)).line_height(px(32.)).text_color(t.accent).child(title_text))
                .child(div().ml(px(-8.)).child(skin::ornament(t)))
                .child(div().text_size(px(T_BODY + 1.)).line_height(px(20.)).text_color(t.text).child(subtitle.into()))
                .when_some(actions, |d, a| d.child(div().pt(px(14.)).flex().flex_row().child(a))),
        )
        .children(skin::sketch(t, title))
}
