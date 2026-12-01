//! Backup: save the player's profile (hotkeys, game options, campaign progress, mod list and
//! optionally saved games and local mods) to a zip, and restore it after a reinstall or on
//! another PC (sensei_core::backup).

use crate::app::SenseiApp;
use crate::model::{format_size, BackupRow, Include};
use crate::theme::{Theme, T_BODY, T_SMALL};
use crate::ui::{self, Btn, Kind, Row, Tone};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, PathPromptOptions, SharedString};
use std::path::PathBuf;

/// "2026-11-28T21:14:03+01:00" -> "2026-11-28 21:14".
fn short_when(s: &str) -> String {
    s.get(..16).unwrap_or(s).replace('T', " ")
}

fn what(inc: Include) -> String {
    let mut parts = vec!["Hotkeys, options, campaign progress, mod list"];
    if inc.saves {
        parts.push("saved games");
    }
    if inc.local_mods {
        parts.push("local mods");
    }
    parts.join(", ")
}

impl SenseiApp {
    fn backup_now(&mut self, cx: &mut Context<Self>) {
        let inc = self.model.backup.include;
        if self.engine.is_some() {
            self.live(None, cx, move |e| e.backup_create(inc).map(|_| "Backup saved.".to_string()));
        } else {
            let b = &mut self.model.backup;
            b.rows.insert(0, BackupRow { path: format!("demo-{}", b.rows.len()), label: String::new(), created: "2026-12-01T12:30".into(), build: "101.103.57257.0".into(), include: inc, files: 20, bytes: 52_000 });
            self.show_toast(Tone::Good, "Backup saved.", cx);
        }
    }

    fn backup_restore(&mut self, path: String, cx: &mut Context<Self>) {
        self.model.backup.confirm_restore = None;
        if self.engine.is_some() {
            self.live(None, cx, move |e| {
                let n = e.backup_restore(&path)?;
                Ok(format!("Restored {n} files. Your previous setup was saved as a backup first."))
            });
        } else {
            self.show_toast(Tone::Good, "Restored. Your previous setup was saved as a backup first.", cx);
        }
    }

    fn backup_delete(&mut self, path: String, cx: &mut Context<Self>) {
        self.model.backup.rows.retain(|r| r.path != path);
        cx.notify();
        if self.engine.is_some() {
            self.live(None, cx, move |e| e.backup_delete(&path).map(|_| "Backup moved to the Recycle Bin.".to_string()));
        }
    }

    fn backup_import(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Import backup".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(p): Option<PathBuf> = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                if this.engine.is_some() {
                    this.live(None, cx, move |e| e.backup_import(&p).map(|_| "Backup imported. Restore it from the list.".to_string()));
                }
            });
        })
        .detach();
    }

    pub fn render_backup(&mut self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let b = &self.model.backup;
        let busy = self.pending > 0;
        let running = self.model.game.running;
        let linked = self.model.game.dir.is_some() || self.model.demo;
        let inc = b.include;
        let total = b.size_profile + if inc.saves { b.size_saves } else { 0 } + if inc.local_mods { b.size_local_mods } else { 0 };

        let switch = |id: &'static str, title: &'static str, size: u64, on: bool, cx: &mut Context<Self>, set: fn(&mut Include, bool)| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.))
                .child(ui::toggle(id, on, busy, t, cx.listener(move |this, _, _, cx| {
                    set(&mut this.model.backup.include, !on);
                    cx.notify();
                })))
                .child(div().text_size(px(T_BODY)).text_color(t.text).child(title))
                .child(div().text_size(px(T_SMALL)).text_color(t.muted).child(if size == 0 { "none".to_string() } else { format_size(size) }))
        };
        let create = ui::card(t)
            .p(px(24.))
            .gap(px(18.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(24.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(4.))
                            .child(div().text_size(px(18.)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).child("Back up your profile"))
                            .child(div().text_size(px(T_BODY)).line_height(px(20.)).text_color(t.muted).child(
                                "Your hotkeys, game options, campaign progress and mod list in one file. Bring them back after a reinstall, or copy the file to another PC and import it there.",
                            )),
                    )
                    .child(
                        Btn::new("backup-now", Kind::Primary)
                            .icon("hard-drives")
                            .label(format!("Back up now ({})", format_size(total)))
                            .disabled(busy || !linked)
                            .render(t, cx.listener(|this, _, _, cx| this.backup_now(cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(32.))
                    .child(switch("inc-saves", "Saved games and replays", b.size_saves, inc.saves, cx, |i, v| i.saves = v))
                    .child(switch("inc-local", "Local mods", b.size_local_mods, inc.local_mods, cx, |i, v| i.local_mods = v)),
            );

        let mut rows: Vec<AnyElement> = Vec::new();
        for r in &b.rows {
            let confirming = b.confirm_restore.as_deref() == Some(r.path.as_str());
            let (p1, p2, p3) = (r.path.clone(), r.path.clone(), r.path.clone());
            let title = if r.label.is_empty() { format!("Backup of {}", short_when(&r.created)) } else { r.label.clone() };
            let mut detail = vec![what(r.include)];
            if !r.label.is_empty() {
                detail.insert(0, short_when(&r.created));
            }
            if !r.build.is_empty() {
                detail.push(format!("build {}", r.build));
            }
            let controls = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.))
                .child(if confirming {
                    Btn::new(SharedString::from(format!("restore-yes-{}", r.path)), Kind::Primary)
                        .label("Yes, restore")
                        .compact()
                        .disabled(busy || running)
                        .render(t, cx.listener(move |this, _, _, cx| this.backup_restore(p1.clone(), cx)))
                        .into_any_element()
                } else {
                    Btn::new(SharedString::from(format!("restore-{}", r.path)), Kind::Secondary)
                        .label("Restore")
                        .compact()
                        .disabled(busy || running)
                        .render(t, cx.listener(move |this, _, _, cx| {
                            this.model.backup.confirm_restore = Some(p2.clone());
                            cx.notify();
                        }))
                        .into_any_element()
                })
                .child(ui::icon_button(SharedString::from(format!("bdel-{}", r.path)), "trash", "Move this backup to the Recycle Bin", t, cx.listener(move |this, _, _, cx| {
                    this.backup_delete(p3.clone(), cx)
                })));
            let mut row = Row::new(title)
                .icon(if r.label == "Before restore" { "arrow-counter-clockwise" } else { "hard-drives" }, t)
                .summary(detail.join("  ·  "))
                .meta(120., vec![div().text_size(px(T_SMALL)).text_color(t.muted).child(format!("{} files · {}", r.files, format_size(r.bytes))).into_any_element()])
                .control(150., controls);
            if confirming {
                row = row.note("Files in the backup replace the ones in your profile. Your current setup is backed up first, so this can be undone.", t.warn);
            }
            rows.push(row.render(t).into_any_element());
        }

        let header_actions = div()
            .flex()
            .flex_row()
            .gap(px(4.))
            .child(Btn::new("backup-import", Kind::Ghost).icon("folder-open").label("Import...").compact().disabled(busy || self.engine.is_none()).render(
                t,
                cx.listener(|this, _, _, cx| this.backup_import(cx)),
            ))
            .child(Btn::new("backup-folder", Kind::Ghost).icon("arrow-square-out").label("Open folder").compact().render(t, cx.listener(|this, _, _, cx| {
                match sensei_core::backup::backups_dir() {
                    Ok(d) => cx.open_with_system(&d),
                    Err(e) => this.show_toast(Tone::Bad, format!("{e:#}"), cx),
                }
            })));

        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header("Backup", "Keep your setup safe: save it, restore it, or move it to another PC. The game has no way to do this itself.", None, t))
            .child(create);
        if running {
            page = page.child(ui::notice(Tone::Warn, "Close the game to restore: it rewrites its profile files when it exits. Backing up works now.", t));
        }
        if let Some(n) = &self.model.notes.backup {
            page = page.child(ui::notice(Tone::Warn, n.clone(), t));
        }
        page.child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_end()
                        .justify_between()
                        .child(ui::section_label("Saved backups", None, t))
                        .child(div().pb(px(6.)).child(header_actions)),
                )
                .child(if rows.is_empty() { ui::notice(Tone::Neutral, "No backups yet. Your first one appears here.", t) } else { ui::list_card(t, rows) }),
        )
        .into_any_element()
    }
}
