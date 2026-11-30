//! Buttons: primary (accent fill, one per screen), secondary (bordered), ghost (text only),
//! danger (destructive). Icon buttons are square ghosts with a tooltip.

use super::tooltip::tip;
use crate::icons::icon;
use crate::theme::{Theme, H_BTN, H_ICON_BTN, RADIUS, T_BODY};
use gpui::{div, prelude::*, px, App, ClickEvent, ElementId, FontWeight, SharedString, Stateful, Div, Window};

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
}

impl Btn {
    pub fn new(id: impl Into<ElementId>, kind: Kind) -> Self {
        Self { id: id.into(), kind, label: None, icon: None, disabled: false, compact: false }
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
    /// 28px tall, for buttons inside list rows.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    pub fn render(self, t: &Theme, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Stateful<Div> {
        let (bg, fg, border, hover_bg, active_bg) = match self.kind {
            Kind::Primary => (t.accent, t.on_accent, t.accent, t.accent_hover, t.accent_pressed),
            Kind::Secondary => (t.surface, t.text, t.border_strong, t.raised, t.border),
            Kind::Ghost => (gpui::transparent_black(), t.text, gpui::transparent_black(), t.raised, t.border),
            Kind::Danger => (gpui::transparent_black(), t.bad, t.bad.opacity(0.55), t.tint(t.bad), t.bad.opacity(0.22)),
        };
        let h = if self.compact { H_ICON_BTN } else { H_BTN };
        let mut b = div()
            .id(self.id)
            .flex()
            .flex_none()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .h(px(h))
            .px(px(if self.label.is_some() { 12. } else { 0. }))
            .when(self.label.is_none(), |d| d.w(px(h)))
            .rounded(px(RADIUS))
            .border_1()
            .border_color(border)
            .bg(bg)
            .text_color(fg)
            .text_size(px(T_BODY))
            .font_weight(if self.kind == Kind::Primary { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
            .whitespace_nowrap();
        if let Some(i) = self.icon {
            b = b.child(icon(i, 16., fg));
        }
        if let Some(l) = self.label {
            b = b.child(l);
        }
        if self.disabled {
            b.opacity(0.45)
        } else {
            b.cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg))
                .on_click(on_click)
        }
    }
}

/// Square ghost button with just an icon and a tooltip (row undo, title-bar style actions).
pub fn icon_button(
    id: impl Into<ElementId>,
    name: &'static str,
    tooltip: &'static str,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (hover, text) = (t.raised, t.text);
    div()
        .id(id)
        .flex_none()
        .size(px(H_ICON_BTN))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS))
        .text_color(t.muted)
        .cursor_pointer()
        .group("iconbtn")
        .hover(move |s| s.bg(hover))
        .child(icon(name, 16., t.muted).group_hover("iconbtn", move |s| s.text_color(text)))
        .tooltip(tip(tooltip))
        .on_click(on_click)
}

/// A row of mutually exclusive options (theme picker). `on_pick` gets the index.
pub fn segmented(
    id: impl Into<SharedString>,
    options: &[&'static str],
    selected: usize,
    t: &Theme,
    on_pick: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let id: SharedString = id.into();
    let mut wrap = div().flex().flex_row().flex_none().p(px(2.)).gap(px(2.)).rounded(px(RADIUS)).bg(t.raised).border_1().border_color(t.border);
    for (i, label) in options.iter().enumerate() {
        let on = i == selected;
        let pick = on_pick.clone();
        let (surface, text, muted) = (t.surface, t.text, t.muted);
        wrap = wrap.child(
            div()
                .id((id.clone(), i))
                .h(px(26.))
                .px(px(14.))
                .flex()
                .items_center()
                .rounded(px(4.))
                .text_size(px(T_BODY))
                .border_1()
                .border_color(if on { t.border } else { gpui::transparent_black() })
                .when(on, |d| d.bg(surface).text_color(text))
                .when(!on, |d| d.text_color(muted).cursor_pointer().hover(move |s| s.text_color(text)))
                .child(*label)
                .on_click(move |_, w, cx| pick(i, w, cx)),
        );
    }
    wrap
}
