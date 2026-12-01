//! Clean up: disk space the game fills over time (crash dumps, crash reports, old logs, old
//! replays). Everything goes to the Recycle Bin; the game folder is never touched.

use crate::app::SenseiApp;
use crate::model::{format_size, CleanGroup};
use crate::theme::{Theme, T_BODY, T_SMALL};
use crate::ui::{self, Btn, Kind, Row, Tone};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use sensei_core::cleanup::Kind as CleanKind;

/// Replay age choices (days) and their labels.
const AGES: [(u32, &str); 3] = [(30, "30 days"), (90, "90 days"), (365, "1 year")];

fn icon_for(k: CleanKind) -> &'static str {
    match k {
        CleanKind::OldReplays => "film-strip",
        CleanKind::CrashDumps => "warning-circle",
        CleanKind::CrashReports => "info",
        CleanKind::Logs => "stack",
    }
}

impl SenseiApp {
    fn clean_items(&mut self, items: Vec<String>, cx: &mut Context<Self>) {
        if items.is_empty() {
            return;
        }
        if self.engine.is_some() {
            self.live(None, cx, move |e| {
                let n = e.clean(&items)?;
                Ok(if n == 0 { "Nothing left to clean.".to_string() } else { format!("Moved {n} item(s) to the Recycle Bin.") })
            });
        } else {
            let n = items.len();
            for g in self.model.cleanup.groups.iter_mut() {
                if g.items.iter().any(|i| items.contains(i)) || items.is_empty() {
                    g.count = 0;
                    g.bytes = 0;
                    g.items.clear();
                }
            }
            self.show_toast(Tone::Good, format!("Moved {n} item(s) to the Recycle Bin."), cx);
        }
    }

    /// Demo mode has no paths; clean a group by emptying it.
    fn clean_group(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(g) = self.model.cleanup.groups.get(i).cloned() else { return };
        if self.engine.is_none() {
            let g = &mut self.model.cleanup.groups[i];
            let n = g.count;
            g.count = 0;
            g.bytes = 0;
            self.show_toast(Tone::Good, format!("Moved {n} item(s) to the Recycle Bin."), cx);
            return;
        }
        self.clean_items(g.items, cx);
    }

    fn set_replay_age(&mut self, days: u32, cx: &mut Context<Self>) {
        self.model.cleanup.days = days;
        cx.notify();
        if self.engine.is_some() {
            self.live(None, cx, move |e| {
                e.set_cleanup_days(days);
                Ok(String::new())
            });
        }
    }

    pub fn render_cleanup(&mut self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.model.cleanup;
        let total = c.total();
        let busy = self.pending > 0;
        let locked = self.model.game.running;
        let all: Vec<String> = c.groups.iter().flat_map(|g| g.items.clone()).collect();
        let anything = c.groups.iter().any(|g| g.count > 0);

        let hero = ui::card(t).p(px(24.)).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(28.))
                .child(
                    div()
                        .flex_none()
                        .font_family(t.title_font)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(44.))
                        .line_height(px(50.))
                        .text_color(if anything { t.text } else { t.muted })
                        .child(format_size(total)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(4.))
                        .child(div().text_size(px(18.)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).child(if anything { "Can be freed now" } else { "Nothing to clean" }))
                        .child(div().text_size(px(T_BODY)).line_height(px(20.)).text_color(t.muted).child(
                            "Everything goes to the Recycle Bin, so you can still restore it from there. Saved games, mods and the game folder are never touched.",
                        )),
                )
                .child(Btn::new("clean-all", Kind::Primary).icon("broom").label("Clean all").disabled(!anything || busy || locked).render(
                    t,
                    cx.listener(move |this, _, _, cx| {
                        if this.engine.is_some() {
                            this.clean_items(all.clone(), cx);
                        } else {
                            for i in 0..this.model.cleanup.groups.len() {
                                this.clean_group(i, cx);
                            }
                        }
                    }),
                )),
        );

        let rows: Vec<AnyElement> = c
            .groups
            .iter()
            .enumerate()
            .map(|(i, g): (usize, &CleanGroup)| {
                let what = if g.count == 0 {
                    "Nothing here".to_string()
                } else if g.count == 1 {
                    "1 item".to_string()
                } else {
                    format!("{} items", g.count)
                };
                Row::new(g.kind.title())
                    .icon(icon_for(g.kind), t)
                    .summary(g.kind.summary())
                    .title_extra(div().text_size(px(T_SMALL)).text_color(t.muted).child(what))
                    .meta(90., vec![div().text_size(px(T_BODY)).font_weight(FontWeight::SEMIBOLD).text_color(if g.count > 0 { t.text } else { t.faint }).child(if g.count > 0 { format_size(g.bytes) } else { "-".to_string() }).into_any_element()])
                    .control(
                        170.,
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(6.))
                            .child({
                                let folder = g.folder.clone();
                                Btn::new(SharedString::from(format!("open-{i}")), Kind::Ghost)
                                    .icon("folder-open")
                                    .label("Open")
                                    .compact()
                                    .disabled(folder.is_none())
                                    .render(t, cx.listener(move |this, _, _, cx| match &folder {
                                        Some(f) => cx.open_with_system(std::path::Path::new(f)),
                                        None => this.show_toast(Tone::Neutral, "That folder does not exist on this PC.", cx),
                                    }))
                            })
                            .child(
                                Btn::new(SharedString::from(format!("clean-{i}")), Kind::Secondary)
                                    .label("Clean")
                                    .compact()
                                    .disabled(g.count == 0 || busy || locked)
                                    .render(t, cx.listener(move |this, _, _, cx| this.clean_group(i, cx))),
                            ),
                    )
                    .render(t)
                    .into_any_element()
            })
            .collect();

        let days = c.days;
        let selected = AGES.iter().position(|(d, _)| *d == days).unwrap_or(1);
        let labels: Vec<&'static str> = AGES.iter().map(|(_, l)| *l).collect();
        let age = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.))
            .text_size(px(T_BODY))
            .text_color(t.muted)
            .child("Replays count as old after")
            .child(ui::segmented("replay-age", &labels, selected, t, {
                let view = cx.entity().downgrade();
                move |ix, _, cx| {
                    let _ = view.update(cx, |this, cx| this.set_replay_age(AGES[ix].0, cx));
                }
            }));

        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header("Clean up", "Free the disk space the game fills over time: crash dumps, crash reports, old logs and replays.", None, t))
            .child(hero);
        if locked {
            page = page.child(ui::notice(Tone::Warn, "Close the game first: it keeps its current log and replay open.", t));
        }
        if self.model.game.dir.is_none() && !self.model.demo {
            page = page.child(ui::notice(Tone::Neutral, "Link the game to find its files.", t));
        }
        page.child(
            div()
                .flex()
                .flex_col()
                .child(ui::section_label("What can go", None, t))
                .child(ui::list_card(t, rows))
                .child(div().pt(px(14.)).child(age)),
        )
        .into_any_element()
    }
}
