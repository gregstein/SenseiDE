//! The one list row used everywhere: lead (icon tile or checkbox), title + summary, meta
//! (pills/tags, fixed width so they line up across rows), control, trailing slot (undo).

use crate::icons::icon;
use crate::theme::{Theme, T_BODY, T_TITLE};
use gpui::{div, prelude::*, px, AnyElement, Div, FontWeight, Hsla, SharedString};

pub struct Row {
    lead: Option<AnyElement>,
    title: SharedString,
    title_extra: Vec<AnyElement>,
    summary: Option<SharedString>,
    note: Option<(SharedString, Hsla)>,
    meta: Vec<AnyElement>,
    meta_w: f32,
    control: Option<AnyElement>,
    control_w: f32,
    trailing: Option<Option<AnyElement>>,
    first: bool,
    dim: bool,
}

impl Row {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            lead: None,
            title: title.into(),
            title_extra: vec![],
            summary: None,
            note: None,
            meta: vec![],
            meta_w: 0.,
            control: None,
            control_w: 0.,
            trailing: None,
            first: false,
            dim: false,
        }
    }
    /// Line icon in a 32px tinted round tile.
    pub fn icon(mut self, name: &str, t: &Theme) -> Self {
        self.lead = Some(
            div().flex_none().size(px(32.)).rounded(px(16.)).bg(t.raised).flex().items_center().justify_center().child(icon(name, 17., t.text)).into_any_element(),
        );
        self
    }
    /// Impact after the title: "High impact" on a sunset tint, other levels in plain text.
    pub fn impact(self, word: &str, t: &Theme) -> Self {
        if word.is_empty() {
            return self;
        }
        let high = word.eq_ignore_ascii_case("high");
        let w = div()
            .flex_none()
            .h(px(20.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(10.))
            .when(high, |d| d.bg(t.sun.opacity(0.28)).text_color(t.text))
            .when(!high, |d| d.text_color(t.muted))
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .child(format!("{word} impact"));
        self.title_extra(w)
    }
    pub fn lead(mut self, el: impl IntoElement) -> Self {
        self.lead = Some(el.into_any_element());
        self
    }
    /// Small element right after the title (e.g. the "needs admin" shield).
    pub fn title_extra(mut self, el: impl IntoElement) -> Self {
        self.title_extra.push(el.into_any_element());
        self
    }
    pub fn summary(mut self, s: impl Into<SharedString>) -> Self {
        self.summary = Some(s.into());
        self
    }
    /// Third line in a status colour (unavailable reason, partial state).
    pub fn note(mut self, s: impl Into<SharedString>, color: Hsla) -> Self {
        self.note = Some((s.into(), color));
        self
    }
    /// Meta column of `width` px (keep it the same within one list).
    pub fn meta(mut self, width: f32, items: Vec<AnyElement>) -> Self {
        self.meta_w = width;
        self.meta = items;
        self
    }
    pub fn control(mut self, width: f32, el: impl IntoElement) -> Self {
        self.control_w = width;
        self.control = Some(el.into_any_element());
        self
    }
    /// Reserve the 28px trailing slot (undo); `None` keeps the space empty for alignment.
    pub fn trailing(mut self, el: Option<AnyElement>) -> Self {
        self.trailing = Some(el);
        self
    }
    pub fn first(mut self, first: bool) -> Self {
        self.first = first;
        self
    }
    pub fn dim(mut self, dim: bool) -> Self {
        self.dim = dim;
        self
    }

    pub fn render(self, t: &Theme) -> Div {
        let mut title_line = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .min_w(px(0.))
            .child(div().text_size(px(T_TITLE)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(t.text).truncate().child(self.title));
        for e in self.title_extra {
            title_line = title_line.child(e);
        }
        let mut text = div().flex().flex_col().flex_1().min_w(px(0.)).gap(px(2.)).child(title_line);
        if let Some(s) = self.summary {
            text = text.child(div().text_size(px(T_BODY)).line_height(px(20.)).text_color(t.muted).child(s));
        }
        if let Some((n, c)) = self.note {
            text = text.child(div().text_size(px(T_BODY)).line_height(px(20.)).text_color(c).child(n));
        }
        let body = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(16.))
            .px(px(20.))
            .py(px(12.))
            .min_h(px(60.))
            .when_some(self.lead, |d, l| d.child(l))
            .child(text.when(self.dim, |d| d.opacity(0.6)))
            .when(self.meta_w > 0., |d| {
                d.child(div().flex_none().w(px(self.meta_w)).flex().flex_row().items_center().justify_end().gap(px(12.)).children(self.meta))
            })
            .when_some(self.control, |d, c| d.child(div().flex_none().w(px(self.control_w)).flex().flex_row().items_center().justify_end().child(c)))
            .when_some(self.trailing, |d, tr| {
                d.child(div().flex_none().w(px(28.)).flex().items_center().justify_center().when_some(tr, |d, e| d.child(e)))
            });
        let _ = self.first;
        body
    }
}
