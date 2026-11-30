//! Settings: appearance, game folder, data folder, about.

use crate::app::SenseiApp;
use crate::theme::{Mode, Theme, T_SMALL};
use crate::ui::{self, Btn, Kind, Row, Tone};
use gpui::{div, prelude::*, px, AnyElement, Context, PathPromptOptions, Window};

impl SenseiApp {
    /// Saves the manual game folder (None = auto-detect) and swaps in a re-detected engine.
    fn set_game_dir(&mut self, dir: Option<std::path::PathBuf>, cx: &mut Context<Self>) {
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
                        if found {
                            this.show_toast(Tone::Good, "Game folder saved.", cx);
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

    fn choose_game_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Use this folder".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(dir) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| this.set_game_dir(Some(dir), cx));
        })
        .detach();
    }

    pub fn render_settings(&mut self, t: &Theme, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        let theme_pick = ui::segmented("theme", &["Dark", "Light"], if t.mode == Mode::Dark { 0 } else { 1 }, t, move |i, window, cx| {
            let _ = view.update(cx, |this, cx| this.set_theme(if i == 0 { Mode::Dark } else { Mode::Light }, window, cx));
        });
        let appearance = ui::list_card(
            t,
            vec![Row::new("Theme").icon("monitor", t).first(true).summary("Dark is easier on the eyes next to the game.").control(160., theme_pick).render(t).into_any_element()],
        );

        let manual = self.model.settings.manual_dir.is_some();
        let dir_text = self.model.game.dir.clone().unwrap_or_else(|| "Not found".into());
        let game_btns = div()
            .flex()
            .flex_row()
            .gap(px(8.))
            .when(manual, |d| {
                d.child(Btn::new("auto-dir", Kind::Ghost).label("Auto-detect").compact().render(t, cx.listener(|this, _, _, cx| this.set_game_dir(None, cx))))
            })
            .child(Btn::new("pick-dir", Kind::Secondary).icon("folder-open").label("Choose").compact().render(t, cx.listener(|this, _, _, cx| this.choose_game_dir(cx))));
        let data_dir = self.model.settings.data_dir.clone();
        let game = ui::list_card(
            t,
            vec![
                Row::new("Game folder")
                    .icon("folder", t)
                    .first(true)
                    .summary(format!("{dir_text}{}", if manual { " (chosen by you)" } else { " (found through Steam)" }))
                    .control(200., game_btns)
                    .render(t)
                    .into_any_element(),
                Row::new("Backups and undo log")
                    .icon("hard-drives", t)
                    .summary(data_dir.clone())
                    .control(
                        200.,
                        Btn::new("open-data", Kind::Secondary).icon("arrow-square-out").label("Open folder").compact().render(t, cx.listener(move |this, _, _, cx| {
                            let path = if this.model.demo {
                                std::env::var("APPDATA").map(|a| std::path::Path::new(&a).join("SenseiDE")).ok()
                            } else {
                                Some(std::path::PathBuf::from(&this.model.settings.data_dir))
                            };
                            match path.filter(|p| p.exists()) {
                                Some(p) => cx.open_with_system(&p),
                                None => this.show_toast(Tone::Neutral, "The folder is created with the first change.", cx),
                            }
                        })),
                    )
                    .render(t)
                    .into_any_element(),
            ],
        );

        let section = |label: &'static str, body: gpui::Div| div().flex().flex_col().child(ui::section_label(label, None, t)).child(body);
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header("Settings", "How SenseiDE looks and where it finds the game.", None, t))
            .child(section("Appearance", appearance))
            .child(section("Game", game))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .text_size(px(T_SMALL))
                    .text_color(t.faint)
                    .child(format!("SenseiDE {} · MIT license", env!("CARGO_PKG_VERSION")))
                    .child("Icons: Phosphor (MIT). Not affiliated with Microsoft or Forgotten Empires."),
            )
            .into_any_element()
    }
}
