//! A one-line tooltip: the only popover with a shadow besides toasts.

use crate::theme::{self, Theme, RADIUS, T_SMALL};
use gpui::{div, prelude::*, px, AnyView, App, Context, SharedString, Window};

pub struct Tip {
    text: SharedString,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t: Theme = theme::get(cx);
        div()
            .font_family(t.font)
            .text_size(px(T_SMALL))
            .text_color(t.text)
            .bg(gpui::rgb(0x14110D))
            .border_1()
            .border_color(t.border_strong)
            .rounded(px(RADIUS))
            .shadow(t.popover_shadow())
            .px(px(8.))
            .py(px(4.))
            .child(self.text.clone())
    }
}

/// Builder for `.tooltip(...)` on any stateful element.
pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text: SharedString = text.into();
    move |_, cx| cx.new(|_| Tip { text: text.clone() }).into()
}
