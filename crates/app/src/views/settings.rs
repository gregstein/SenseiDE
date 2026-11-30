//! Settings: the linked install (and the others core can see), data folder, about.

use crate::app::SenseiApp;
use crate::theme::{Theme, T_SMALL};
use crate::ui::{self, Btn, Kind, Row, Tone};
use gpui::{div, prelude::*, px, AnyElement, Context, PathPromptOptions, SharedString, Window};
use std::path::PathBuf;

impl SenseiApp {
    /// Saves the manual game folder (None = auto-detect), swaps in a re-detected engine and
    /// switches the skin to that install's art.
    pub fn set_game_dir(&mut self, dir: Option<PathBuf>, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            if let Some(d) = dir {
                let d = d.display().to_string();
                self.model.settings.manual_dir = Some(d.clone());
                self.model.game.dir = Some(d);
            } else {
                self.model.settings.manual_dir = None;
            }
            self.show_toast(Tone::Good, "Game folder saved.", cx);
            return;
        };
        self.pending += 1;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let e = engine.set_game_path(dir)?;
                    let m = e.build();
                    anyhow::Ok((e, m))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.pending = this.pending.saturating_sub(1);
                match res {
                    Ok((e, m)) => {
                        let found = e.game.is_some();
                        this.engine = Some(e);
                        this.model = m;
                        this.after_detect(cx);
                        if found {
                            this.show_toast(Tone::Good, "Game linked.", cx);
                        } else {
                            this.show_toast(Tone::Warn, "Saved, but the game was not found there.", cx);
                        }
                    }
                    Err(err) => this.show_toast(Tone::Bad, format!("{err:#}"), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn choose_game_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Use this folder".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(dir) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| this.set_game_dir(Some(dir), cx));
        })
        .detach();
    }

    pub fn render_settings(&mut self, t: &Theme, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let manual = self.model.settings.manual_dir.is_some();
        let busy = self.pending > 0;
        let current = self.model.game.dir.clone();
        let summary = match (&current, &self.model.game.source) {
            (Some(d), Some(s)) => format!("{d} ({s})"),
            (Some(d), None) => d.clone(),
            (None, _) => "Not linked yet.".to_string(),
        };
        let game_btns = div()
            .flex()
            .flex_row()
            .gap(px(8.))
            .when(manual, |d| {
                d.child(Btn::new("auto-dir", Kind::Ghost).label("Auto-detect").compact().disabled(busy).render(t, cx.listener(|this, _, _, cx| this.set_game_dir(None, cx))))
            })
            .child(Btn::new("pick-dir", Kind::Secondary).label("Choose...").compact().disabled(busy).render(t, cx.listener(|this, _, _, cx| this.choose_game_dir(cx))));
        let mut game_rows = vec![Row::new("Linked install").icon("game-controller", t).first(true).summary(summary).control(230., game_btns).render(t).into_any_element()];
        let same = |a: &str, b: &Option<String>| b.as_deref().is_some_and(|b| a.eq_ignore_ascii_case(b.trim_end_matches('\\')) || a.trim_end_matches('\\').eq_ignore_ascii_case(b));
        for (i, (label, path)) in self.model.settings.candidates.iter().enumerate() {
            let in_use = same(path, &current);
            let p = PathBuf::from(path);
            let control: AnyElement = if in_use {
                ui::pill("In use", Tone::Accent, t).into_any_element()
            } else {
                Btn::new(SharedString::from(format!("cand-{i}")), Kind::Secondary)
                    .label("Use this")
                    .compact()
                    .disabled(busy)
                    .render(t, cx.listener(move |this, _, _, cx| this.set_game_dir(Some(p.clone()), cx)))
                    .into_any_element()
            };
            game_rows.push(Row::new(label.clone()).icon("folder", t).summary(path.clone()).control(230., control).render(t).into_any_element());
        }

        let data_dir = self.model.settings.data_dir.clone();
        let data = ui::list_card(
            t,
            vec![Row::new("Backups and undo log")
                .icon("hard-drives", t)
                .first(true)
                .summary(data_dir)
                .control(
                    230.,
                    Btn::new("open-data", Kind::Secondary).label("Open folder").compact().render(t, cx.listener(move |this, _, _, cx| {
                        let path = if this.model.demo {
                            std::env::var("APPDATA").map(|a| std::path::Path::new(&a).join("SenseiDE")).ok()
                        } else {
                            Some(PathBuf::from(&this.model.settings.data_dir))
                        };
                        match path.filter(|p| p.exists()) {
                            Some(p) => cx.open_with_system(&p),
                            None => this.show_toast(Tone::Neutral, "The folder is created with the first change.", cx),
                        }
                    })),
                )
                .render(t)
                .into_any_element()],
        );

        let look = if t.skin.game() {
            "The window uses the game's own art and fonts, read from your install."
        } else {
            "Link the game to use its own art and fonts. Until then SenseiDE draws a close copy."
        };
        let section = |label: &'static str, body: gpui::Div| div().flex().flex_col().child(ui::section_label(label, None, t)).child(body);
        div()
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(ui::page_header("Settings", "Where SenseiDE finds the game and keeps its backups.", None, t))
            .child(section("Game", ui::list_card(t, game_rows)))
            .child(section("Data", data))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .text_size(px(T_SMALL))
                    .text_color(t.faint)
                    .child(look)
                    .child(format!("SenseiDE {} · MIT license", env!("CARGO_PKG_VERSION")))
                    .child("Not affiliated with Microsoft or Forgotten Empires. Game art and fonts belong to their owners and are never copied by SenseiDE."),
            )
            .into_any_element()
    }
}
