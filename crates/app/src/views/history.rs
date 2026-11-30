//! Undo history: every journal entry, newest first, each undoable on its own
//! (sensei_core::Journal).

use crate::app::SenseiApp;
use crate::theme::{Theme, T_SMALL};
use crate::ui::{self, Btn, Kind, Row, Tone};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

impl SenseiApp {
    pub fn render_history(&mut self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let empty = self.model.history.is_empty();
        let actions = Btn::new("undo-everything", Kind::Danger)
            .icon("arrow-counter-clockwise")
            .label("Undo everything")
            .disabled(empty || self.pending > 0)
            .render(t, cx.listener(|this, _, _, cx| this.undo_all(cx)));
        let rows: Vec<AnyElement> = self
            .model
            .history
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let id = h.tweak.clone();
                Row::new(h.title.clone())
                    .icon(&h.icon, t)
                    .first(i == 0)
                    .summary(format!("{} · build {}", h.when, h.build))
                    .note(h.changes.join("\n"), t.faint)
                    .control(
                        88.,
                        Btn::new(SharedString::from(format!("hist-{i}")), Kind::Secondary)
                            .label("Undo")
                            .compact()
                            .render(t, cx.listener(move |this, _, _, cx| {
                                this.revert_tweak(&id, cx);
                                if this.engine.is_none() {
                                    this.show_toast(Tone::Good, "Undone. The original values are back.", cx);
                                }
                            })),
                    )
                    .render(t)
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header("Undo history", "Everything SenseiDE changed, with the original values it saved first.", Some(actions.into_any_element()), t))
            .child(if empty {
                ui::notice(Tone::Neutral, "Nothing to undo. Changes you make show up here, newest first.", t)
            } else {
                ui::list_card(t, rows)
            })
            .child(div().text_size(px(T_SMALL)).text_color(t.faint).child(
                "If SenseiDE is ever removed without undoing, Steam's \"Verify integrity of game files\" also restores the game folder.",
            ))
            .into_any_element()
    }
}
