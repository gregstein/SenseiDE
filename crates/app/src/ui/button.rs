//! Buttons: flat fills, fully round, sentence case. Primary = vermilion (one per screen,
//! the action that matters), secondary = a tint of the ink, danger = red, ghost = vermilion
//! text only. Icon buttons are round and quiet until hovered.

use super::tooltip::tip;
use crate::icons::icon;
use crate::theme::{Theme, H_BTN, H_ICON_BTN};
use gpui::{div, prelude::*, px, App, ClickEvent, Div, ElementId, FontWeight, SharedString, Stateful, Window};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

pub struct Btn {
    id: ElementId,
    kind: Kind,
    label: Option<SharedString>,
    icon: Option<&'static str>,
    disabled: bool,
    compact: bool,
    large: bool,
    on_dark: bool,
}

impl Btn {
    pub fn new(id: impl Into<ElementId>, kind: Kind) -> Self {
        Self { id: id.into(), kind, label: None, icon: None, disabled: false, compact: false, large: false, on_dark: false }
    }
    pub fn label(mut self, l: impl Into<SharedString>) -> Self {
        self.label = Some(l.into());
        self
    }
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }
    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }
    /// 30px tall, for buttons inside list rows.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }
    /// 44px tall (Play).
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }
    /// Sits on the indigo field (the banner): secondary and disabled faces lighten.
    pub fn on_dark(mut self) -> Self {
        self.on_dark = true;
        self
    }

    pub fn render(self, t: &Theme, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Stateful<Div> {
        let h = if self.large {
            44.
        } else if self.compact {
            30.
        } else {
            H_BTN
        };
        let size = if self.large { 16. } else { 14. };
        let (bg, hover_bg, fg) = match (self.kind, self.on_dark) {
            (Kind::Primary, _) => (Some(t.accent), Some(t.accent_hover), t.on_accent),
            (Kind::Danger, _) => (Some(t.bad), Some(t.bad.opacity(0.85)), t.on_accent),
            (Kind::Secondary, false) => (Some(t.text.opacity(0.07)), Some(t.text.opacity(0.12)), t.text),
            (Kind::Secondary, true) => (Some(t.on_field.opacity(0.14)), Some(t.on_field.opacity(0.22)), t.on_field),
            (Kind::Ghost, false) => (None, Some(t.accent_soft), t.accent_hover),
            (Kind::Ghost, true) => (None, Some(t.on_field.opacity(0.12)), t.on_field),
        };
        let (bg, fg) = if self.disabled {
            let quiet = if self.on_dark { t.on_field.opacity(0.10) } else { t.text.opacity(0.06) };
            let fg = if self.on_dark { t.on_field.opacity(0.45) } else { t.faint };
            (bg.map(|_| quiet), fg)
        } else {
            (bg, fg)
        };
        let has_label = self.label.is_some();
        let mut b = div()
            .id(self.id)
            .flex()
            .flex_none()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .h(px(h))
            .rounded(px(h / 2.))
            .px(px(if has_label { if self.large { 28. } else if self.compact { 14. } else { 18. } } else { 0. }))
            .when(!has_label, |d| d.w(px(h)))
            .text_color(fg)
            .text_size(px(size))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .when_some(bg, |d, c| d.bg(c));
        if let Some(i) = self.icon {
            b = b.child(icon(i, size + 2., fg));
        }
        if let Some(l) = self.label {
            b = b.child(l);
        }
        if self.disabled {
            b
        } else {
            b.cursor_pointer().when_some(hover_bg, |d, c| d.hover(move |s| s.bg(c))).active(|s| s.opacity(0.85)).on_click(on_click)
        }
    }
}

/// Small round button with an icon and a tooltip (row undo).
pub fn icon_button(
    id: impl Into<ElementId>,
    name: &'static str,
    tooltip: &'static str,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (hover_bg, hover_fg) = (t.accent_soft, t.accent_hover);
    div()
        .id(id)
        .group("iconbtn")
        .flex_none()
        .size(px(H_ICON_BTN))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(H_ICON_BTN / 2.))
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(icon(name, 16., t.muted).group_hover("iconbtn", move |s| s.text_color(hover_fg)))
        .tooltip(tip(tooltip))
        .on_click(on_click)
}

/// Mutually exclusive options in one tinted track; the chosen one is white with ink text.
pub fn segmented(
    id: impl Into<SharedString>,
    options: &[&'static str],
    selected: usize,
    t: &Theme,
    on_pick: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let id: SharedString = id.into();
    let mut wrap = div().flex().flex_row().flex_none().p(px(3.)).gap(px(2.)).rounded(px(16.)).bg(t.text.opacity(0.07));
    let hover = t.text.opacity(0.06);
    for (i, label) in options.iter().enumerate() {
        let on = i == selected;
        let pick = on_pick.clone();
        wrap = wrap.child(
            div()
                .id((id.clone(), i))
                .h(px(26.))
                .min_w(px(34.))
                .px(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(13.))
                .text_size(px(13.))
                .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                .text_color(if on { t.text } else { t.muted })
                .when(on, |d| d.bg(t.surface))
                .when(!on, |d| d.cursor_pointer().hover(move |s| s.bg(hover)).on_click(move |_, w, cx| pick(i, w, cx)))
                .child(*label),
        );
    }
    wrap
}
