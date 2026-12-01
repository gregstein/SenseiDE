//! A one-line tooltip: indigo with seashell text. It floats, so it has a shadow.

use crate::theme::{self, Theme, T_SMALL};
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
            .text_color(t.on_field)
            .bg(t.field)
            .rounded(px(5.))
            .shadow(t.popover_shadow())
            .max_w(px(340.))
            .px(px(10.))
            .py(px(6.))
            .child(self.text.clone())
    }
}

/// Builder for `.tooltip(...)` on any stateful element.
pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text: SharedString = text.into();
    move |_, cx| cx.new(|_| Tip { text: text.clone() }).into()
}
