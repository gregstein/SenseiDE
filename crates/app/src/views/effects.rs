//! Effects: one row per particle atlas file (sensei_core::effects). Check rows and hide them,
//! or restore one or all from backup.

use crate::app::SenseiApp;
use crate::model::format_size;
use crate::theme::{Theme, T_SMALL};
use crate::ui::{self, Btn, Kind, Row, Tone};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

impl SenseiApp {
    fn hide_selected_effects(&mut self, cx: &mut Context<Self>) {
        let files: Vec<String> = self.model.effects.iter().filter(|e| e.selected && e.enabled).map(|e| e.id.clone()).collect();
        if files.is_empty() {
            return;
        }
        let n = files.len();
        if self.engine.is_some() {
            self.live(None, cx, move |e| e.disable_effects(&files).map(|_| format!("Hid {n} effect(s). Originals are backed up.")));
        } else {
            for e in self.model.effects.iter_mut().filter(|e| e.selected) {
                e.enabled = false;
                e.has_backup = true;
            }
            self.show_toast(Tone::Good, format!("Hid {n} effect(s). Originals are backed up."), cx);
        }
        for e in self.model.effects.iter_mut() {
            e.selected = false;
        }
    }

    fn restore_effects(&mut self, file: Option<String>, cx: &mut Context<Self>) {
        if self.engine.is_some() {
            self.live(None, cx, move |e| match file {
                Some(f) => e.restore_effects(Some(&[f])).map(|_| "Effect restored from backup.".to_string()),
                None => e.restore_effects(None).map(|_| "All effects restored from backup.".to_string()),
            });
        } else {
            for e in self.model.effects.iter_mut().filter(|e| file.as_ref().is_none_or(|f| *f == e.id)) {
                e.enabled = true;
                e.has_backup = false;
            }
            self.show_toast(Tone::Good, "Restored from backup.", cx);
        }
    }

    pub fn render_effects(&mut self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let locked = self.model.game.running;
        let hidden = self.model.effects.iter().filter(|e| !e.enabled).count();
        let selected = self.model.effects.iter().filter(|e| e.selected && e.enabled).count();
        let busy = self.pending > 0;
        let actions = div()
            .flex()
            .flex_row()
            .gap(px(8.))
            .child(
                Btn::new("fx-restore", Kind::Secondary)
                    .icon("arrow-counter-clockwise")
                    .label("Restore all")
                    .disabled(hidden == 0 || locked || busy)
                    .render(t, cx.listener(|this, _, _, cx| this.restore_effects(None, cx))),
            )
            .child(
                Btn::new("fx-hide", Kind::Primary)
                    .icon("eye-slash")
                    .label(if selected > 0 { format!("Hide selected ({selected})") } else { "Hide selected".to_string() })
                    .disabled(selected == 0 || locked || busy)
                    .render(t, cx.listener(|this, _, _, cx| this.hide_selected_effects(cx))),
            );

        let total: u64 = self.model.effects.iter().map(|e| e.size).sum();
        let selectable = self.model.effects.iter().filter(|e| e.enabled).count();
        let all_selected = selectable > 0 && selected == selectable;
        let select_all: AnyElement = if selectable > 0 && !locked {
            ui::checkbox("fx-all", all_selected, t, cx.listener(move |this, _, _, cx| {
                for e in this.model.effects.iter_mut().filter(|e| e.enabled) {
                    e.selected = !all_selected;
                }
                cx.notify();
            }))
            .into_any_element()
        } else {
            div().w(px(18.)).into_any_element()
        };
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(16.))
            .px(px(20.))
            .h(px(40.))
            .bg(t.raised.opacity(0.5))
            .text_size(px(T_SMALL))
            .font_family(t.title_font).font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(t.muted)
            .child(select_all)
            .child(div().flex_1().child(if selected > 0 { format!("Effect ({selected} selected)") } else { "Effect".to_string() }))
            .child(div().w(px(80.)).flex().justify_end().child("Size"))
            .child(div().w(px(72.)).flex().justify_end().child("State"))
            .child(div().w(px(28.)));
        let mut rows: Vec<AnyElement> = vec![header.into_any_element()];
        for (i, e) in self.model.effects.iter().enumerate() {
            let restore = (!e.enabled && !locked).then(|| {
                let f = e.id.clone();
                ui::icon_button(SharedString::from(format!("fx-undo-{i}")), "arrow-counter-clockwise", "Restore from backup", t, cx.listener(move |this, _, _, cx| {
                    this.restore_effects(Some(f.clone()), cx)
                }))
                .into_any_element()
            });
            let lead = if e.enabled && !locked {
                ui::checkbox(SharedString::from(format!("fx-{i}")), e.selected, t, cx.listener(move |this, _, _, cx| {
                    if let Some(e) = this.model.effects.get_mut(i) {
                        e.selected = !e.selected;
                    }
                    cx.notify();
                }))
                .into_any_element()
            } else {
                div().w(px(18.)).into_any_element()
            };
            let mut r = Row::new(e.name.clone()).lead(lead).summary(e.files.clone());
            if !e.impact.is_empty() {
                r = r.title_extra(ui::pill(format!("{} impact", e.impact), Tone::Neutral, t));
            }
            rows.push(
                r.meta(80., vec![div().text_size(px(T_SMALL)).text_color(t.muted).child(format_size(e.size)).into_any_element()])
                    .control(72., if e.enabled { ui::pill("Shown", Tone::Neutral, t) } else { ui::pill("Hidden", Tone::Accent, t) })
                    .trailing(restore)
                    .render(t)
                    .into_any_element(),
            );
        }

        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header("Effects", "Hide particle effects one by one. Hidden effects cost no GPU time in big fights.", Some(actions.into_any_element()), t))
            .child(ui::notice(
                Tone::Accent,
                "Hiding an effect swaps its particle atlas for an empty one. Originals are backed up per game build, so an update never brings back a stale file.",
                t,
            ));
        if locked {
            page = page.child(ui::notice(Tone::Warn, "Close the game to hide or restore effects: it keeps these files open.", t));
        }
        if let Some(n) = &self.model.notes.effects {
            page = page.child(ui::notice(Tone::Warn, n.clone(), t));
        }
        page.child(
            div()
                .flex()
                .flex_col()
                .child(ui::section_label(
                    "Particle atlases",
                    Some(format!("{} files, {} · {hidden} hidden", self.model.effects.len(), format_size(total)).into()),
                    t,
                ))
                .child(if self.model.effects.is_empty() {
                    ui::notice(Tone::Neutral, "No particle atlases found for this game build.", t)
                } else {
                    ui::list_card(t, rows)
                }),
        )
        .into_any_element()
    }
}
