//! Patches: the separate, undoable file patches (sensei_core::patches).

use crate::app::SenseiApp;
use crate::model::PatchStatus;
use crate::theme::{Theme, T_SMALL};
use crate::ui::{self, Btn, Kind, Row, Tone};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

impl SenseiApp {
    fn set_patch(&mut self, i: usize, status: PatchStatus, cx: &mut Context<Self>) {
        let Some(p) = self.model.patches.get_mut(i) else { return };
        let (id, title) = (p.id.clone(), p.title.clone());
        let apply = status == PatchStatus::Applied;
        if self.engine.is_some() {
            self.live(None, cx, move |e| {
                if apply {
                    e.apply_patch(&id).map(|_| format!("Applied \"{title}\". Original files are backed up."))
                } else {
                    e.revert_patch(&id).map(|_| format!("Undid \"{title}\". Original files restored."))
                }
            });
            return;
        }
        p.status = status;
        let text = if apply { format!("Applied \"{title}\". Original files are backed up.") } else { format!("Undid \"{title}\". Original files restored.") };
        self.show_toast(Tone::Good, text, cx);
    }

    pub fn render_patches(&mut self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let build = self.model.game.build.clone().unwrap_or_else(|| "unknown".into());
        let rows: Vec<AnyElement> = self
            .model
            .patches
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (label, tone) = match p.status {
                    PatchStatus::NotApplied => ("Not applied", Tone::Neutral),
                    PatchStatus::Applied => ("Applied", Tone::Good),
                    PatchStatus::Outdated => ("Outdated", Tone::Warn),
                    PatchStatus::UnsupportedBuild => ("Unsupported build", Tone::Bad),
                };
                let id = SharedString::from(format!("patch-{}", p.id));
                let control = match p.status {
                    PatchStatus::Applied => Btn::new(id, Kind::Secondary)
                        .icon("arrow-counter-clockwise")
                        .label("Undo")
                        .compact()
                        .render(t, cx.listener(move |this, _, _, cx| this.set_patch(i, PatchStatus::NotApplied, cx))),
                    PatchStatus::Outdated => Btn::new(id, Kind::Secondary)
                        .label("Apply again")
                        .compact()
                        .render(t, cx.listener(move |this, _, _, cx| this.set_patch(i, PatchStatus::Applied, cx))),
                    PatchStatus::NotApplied => Btn::new(id, Kind::Secondary)
                        .label("Apply")
                        .compact()
                        .render(t, cx.listener(move |this, _, _, cx| this.set_patch(i, PatchStatus::Applied, cx))),
                    PatchStatus::UnsupportedBuild => Btn::new(id, Kind::Secondary).label("Apply").compact().disabled(true).render(t, |_, _, _| {}),
                };
                let note = match p.status {
                    PatchStatus::Outdated => Some("A game update changed these files, so the patch was removed.".to_string()),
                    PatchStatus::UnsupportedBuild => Some(p.reason.clone().unwrap_or_else(|| "This patch has no manifest for your game build yet.".into())),
                    _ => None,
                };
                let mut r = Row::new(p.title.clone())
                    .icon("wrench", t)
                    .first(i == 0)
                    .summary(format!("{} {} file{}", p.summary, p.files, if p.files == 1 { "" } else { "s" }))
                    .meta(132., vec![ui::pill(label, tone, t).into_any_element()])
                    .control(112., control);
                if let Some(n) = note {
                    r = r.note(n, t.muted);
                }
                r.render(t).into_any_element()
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header("Patches", "Optional patches to game files, kept apart from Boost.", None, t))
            .child(ui::notice(
                Tone::Warn,
                "Patches change game files. Each one can be undone; they are removed automatically if a game update changes the files.",
                t,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(ui::section_label("Available patches", Some(format!("Game build {build}").into()), t))
                    .child(if rows.is_empty() {
                        ui::notice(Tone::Neutral, format!("No patch is offered for build {build}. The game program is protected against modification, so changing it is unsafe, and everything that does help is already a reversible tweak under Boost and Effects."), t)
                    } else {
                        ui::list_card(t, rows)
                    }),
            )
            .child(div().text_size(px(T_SMALL)).text_color(t.faint).child(
                "Patches never touch the game's program or data files (AoE2DE_s.exe, .dat), so they cannot cause version differences.",
            ))
            .into_any_element()
    }
}
