//! Buttons in the game's style: primary = the red menu button, secondary = the small button
//! in greys, danger = the small red button, ghost = gold text only. Labels are set in the
//! title font in capitals. Icon buttons are small gold-on-dark squares with a tooltip.

use super::tooltip::tip;
use crate::icons::icon;
use crate::skin::{self, Face};
use crate::theme::{Theme, H_BTN, H_ICON_BTN};
use gpui::{div, prelude::*, px, App, ClickEvent, Div, ElementId, SharedString, Stateful, Window};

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
}

impl Btn {
    pub fn new(id: impl Into<ElementId>, kind: Kind) -> Self {
        Self { id: id.into(), kind, label: None, icon: None, disabled: false, compact: false, large: false }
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
    /// 42px tall (Play).
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    pub fn render(self, t: &Theme, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Stateful<Div> {
        let h = if self.large {
            42.
        } else if self.compact {
            28.
        } else {
            H_BTN
        };
        let size = if self.large {
            16.
        } else if self.compact {
            12.
        } else {
            13.
        };
        let label = self.label.map(|l| SharedString::from(t.skin.caps(&l)));
        let ghost = self.kind == Kind::Ghost;
        let fg = if self.disabled {
            t.faint
        } else if ghost {
            t.accent
        } else {
            t.cream
        };
        let face = match self.kind {
            Kind::Primary => Face::Primary,
            Kind::Danger => Face::Danger,
            _ => Face::Secondary,
        };
        let mut b = div()
            .id(self.id)
            .group("btn")
            .relative()
            .flex()
            .flex_none()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .h(px(h))
            .px(px(if label.is_some() { if self.large { 30. } else if self.compact { 14. } else { 20. } } else { 0. }))
            .when(label.is_none(), |d| d.w(px(h)))
            .font_family(t.title_font)
            .text_color(fg)
            .text_size(px(size))
            .whitespace_nowrap();
        if !ghost {
            b = b.children(skin::button_layers(t, face, h, self.disabled, "btn"));
        }
        if let Some(i) = self.icon {
            b = b.child(icon(i, size + 2., fg));
        }
        if let Some(l) = label {
            // Trajan sits high in its line box; nudge it to the optical centre.
            b = b.child(div().pt(px(if t.skin.game() { 2. } else { 1. })).child(l));
        }
        if self.disabled {
            b
        } else {
            let hover = t.accent_hover;
            b.cursor_pointer().when(ghost, |d| d.hover(move |s| s.text_color(hover))).active(|s| s.opacity(0.85)).on_click(on_click)
        }
    }
}

/// Small square button with an icon and a tooltip (row undo).
pub fn icon_button(
    id: impl Into<ElementId>,
    name: &'static str,
    tooltip: &'static str,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (hover_edge, hover_text) = (t.border_strong, t.accent_hover);
    div()
        .id(id)
        .flex_none()
        .size(px(H_ICON_BTN))
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::black().opacity(0.45))
        .border_1()
        .border_color(t.border)
        .cursor_pointer()
        .group("iconbtn")
        .hover(move |s| s.border_color(hover_edge))
        .child(icon(name, 14., t.accent).group_hover("iconbtn", move |s| s.text_color(hover_text)))
        .tooltip(tip(tooltip))
        .on_click(on_click)
}

/// A row of mutually exclusive options: small buttons, the chosen one red with gold text.
pub fn segmented(
    id: impl Into<SharedString>,
    options: &[&'static str],
    selected: usize,
    t: &Theme,
    on_pick: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let id: SharedString = id.into();
    let mut wrap = div().flex().flex_row().flex_none().gap(px(4.));
    for (i, label) in options.iter().enumerate() {
        let on = i == selected;
        let pick = on_pick.clone();
        let h = 26.;
        wrap = wrap.child(
            div()
                .id((id.clone(), i))
                .group("seg")
                .relative()
                .h(px(h))
                .min_w(px(34.))
                .px(px(10.))
                .flex()
                .items_center()
                .justify_center()
                .font_family(t.title_font)
                .text_size(px(12.))
                .text_color(if on { t.accent } else { t.muted })
                .children(skin::button_layers(t, if on { Face::Danger } else { Face::Secondary }, h, false, "seg"))
                .child(div().pt(px(2.)).child(t.skin.caps(label)))
                .when(!on, |d| d.cursor_pointer().on_click(move |_, w, cx| pick(i, w, cx))),
        );
    }
    wrap
}
