//! The root view: title bar, left rail, game status strip, the current page and toasts.
//! All state lives here; pages are `render_*` methods in `views/`.
//!
//! Live mode: every call into sensei-core runs on the background executor ([`SenseiApp::live`]),
//! then a fresh model is swapped in. Demo mode (`--demo`) changes the mock model only.
//!
//! Performance: nothing animates and nothing polls faster than every 2 s (game/watcher check
//! in live mode). The window repaints only when state changes or the pointer hovers something.

use crate::chrome;
use crate::engine::Engine;
use crate::icons::{icon, logo};
use crate::model::{HistoryRow, Model, Page};
use crate::theme::{self, Theme, H_TITLEBAR, T_BODY, T_SMALL, W_RAIL};
use crate::ui::{self, Btn, Kind, SliderPhase, TextInput, Tone};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight, SharedString, Subscription,
    Window,
};
use sensei_core::watcher::{WatchEvent, WatcherHandle};
use sensei_core::{Category, TweakState};
use std::collections::HashMap;
use std::time::Duration;

pub struct SenseiApp {
    pub page: Page,
    pub model: Model,
    pub engine: Option<Engine>,
    /// Live mode: the engine is still starting (first load runs in the background).
    pub loading: bool,
    /// Background actions in flight (buttons that start one are disabled meanwhile).
    pub pending: usize,
    watcher: Option<WatcherHandle>,
    focus: FocusHandle,
    slider_focus: HashMap<String, FocusHandle>,
    pub mod_search: Entity<TextInput>,
    toast: Option<(Tone, SharedString)>,
    toast_seq: u64,
    /// Mods waiting for the "Move to Recycle Bin?" confirmation.
    pub confirm_delete: bool,
    _subs: Vec<Subscription>,
}

impl SenseiApp {
    pub fn new(demo: bool, page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = if demo { Model::demo() } else { Model::empty() };
        let mod_search = cx.new(|cx| TextInput::new(cx, "Search mods"));
        let subs = vec![cx.subscribe(&mod_search, |_, _, _: &ui::text_input::InputEvent, cx| cx.notify())];
        let focus = cx.focus_handle();
        window.focus(&focus);
        let this = Self {
            page,
            model,
            engine: None,
            loading: !demo,
            pending: 0,
            watcher: None,
            focus,
            slider_focus: HashMap::new(),
            mod_search,
            toast: None,
            toast_seq: 0,
            confirm_delete: false,
            _subs: subs,
        };
        if !demo {
            Self::start_live(cx);
        }
        this
    }

    /// Opens the engine and builds the first model off the UI thread, then starts the watcher
    /// and the 2 s game check.
    fn start_live(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let (engine, note) = Engine::open()?;
                    let model = engine.build();
                    anyhow::Ok((engine, note, model))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match res {
                    Ok((engine, note, model)) => {
                        this.watcher = Some(sensei_core::watcher::start(&engine.settings()));
                        let mode = model.theme;
                        this.engine = Some(engine);
                        this.swap_model(model);
                        if theme::get(cx).mode != mode {
                            let t = theme::get(cx).with_mode(mode);
                            cx.set_global(t);
                        }
                        if let Some(n) = note {
                            this.show_toast(Tone::Warn, n, cx);
                        }
                    }
                    Err(e) => this.show_toast(Tone::Bad, format!("SenseiDE could not start its engine: {e:#}"), cx),
                }
                cx.notify();
            });
            let _ = this.update(cx, |_, cx| Self::watch_game(cx));
        })
        .detach();
    }

    /// Every 2 s: is the game running, and what did the watcher do. Repaints only on change.
    fn watch_game(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let running = cx.background_executor().spawn(async { sensei_core::GameInstall::is_running() }).await;
            let alive = this.update(cx, |this, cx| {
                let mut changed = false;
                let mut reload = false;
                let polled = this.watcher.as_ref().map(|w| (w.events(), w.status()));
                if let Some((events, st)) = polled {
                    for ev in events {
                        match ev {
                            WatchEvent::GameStarted { .. } | WatchEvent::GameExited { .. } => reload = true,
                            WatchEvent::Error(e) => this.show_toast(Tone::Warn, e, cx),
                            _ => {}
                        }
                    }
                    let session = st.game_pid.map(|_| {
                        let mut parts = vec!["Playing"];
                        if st.priority_raised {
                            parts.push("High priority");
                        }
                        if st.power_switched_from.is_some() {
                            parts.push("Performance plan");
                        }
                        parts.join(" · ")
                    });
                    if session != this.model.session {
                        this.model.session = session;
                        changed = true;
                    }
                }
                if this.model.game.running != running {
                    this.model.game.running = running;
                    changed = true;
                    reload = true;
                }
                if reload {
                    this.live(None, cx, |_| Ok(String::new()));
                } else if changed {
                    cx.notify();
                }
            });
            if alive.is_err() {
                break;
            }
        })
        .detach();
    }

    /// Replaces the model with a fresh one from the engine, keeping UI-only state (selections).
    fn swap_model(&mut self, mut m: Model) {
        for r in &mut m.mods {
            r.selected = self.model.mods.iter().any(|o| o.id == r.id && o.selected);
        }
        for r in &mut m.effects {
            r.selected = self.model.effects.iter().any(|o| o.id == r.id && o.selected);
        }
        m.session = self.model.session.take();
        m.bench.results = std::mem::take(&mut self.model.bench.results);
        self.model = m;
    }

    /// Runs `f` against the engine off the UI thread, then reloads the model. `f` returns the
    /// toast text ("" = no toast); errors go to the toast with their plain message.
    /// `busy` marks a tweak row as working meanwhile.
    pub fn live(&mut self, busy: Option<&str>, cx: &mut Context<Self>, f: impl FnOnce(&Engine) -> anyhow::Result<String> + Send + 'static) {
        let Some(engine) = self.engine.clone() else { return };
        if let Some(id) = busy {
            if let Some(r) = self.model.tweak_mut(id) {
                r.busy = true;
            }
        }
        self.pending += 1;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let r = f(&engine);
                    (r, engine.build(), engine.settings())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let (r, model, settings) = res;
                this.pending = this.pending.saturating_sub(1);
                this.swap_model(model);
                if let Some(w) = &this.watcher {
                    w.update(&settings);
                }
                match r {
                    Ok(msg) if !msg.is_empty() => this.show_toast(Tone::Good, msg, cx),
                    Ok(_) => {}
                    Err(e) => this.show_toast(Tone::Bad, format!("{e:#}"), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn slider_focus(&mut self, id: &str, cx: &mut Context<Self>) -> FocusHandle {
        self.slider_focus.entry(id.to_string()).or_insert_with(|| cx.focus_handle().tab_stop(true)).clone()
    }

    pub fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            self.confirm_delete = false;
            cx.notify();
        }
    }

    pub fn show_toast(&mut self, tone: Tone, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.toast_seq += 1;
        let seq = self.toast_seq;
        self.toast = Some((tone, text.into()));
        cx.notify();
        // Errors stay a little longer so the message can be read.
        let secs = if tone == Tone::Bad { 7 } else { 4 };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(secs)).await;
            let _ = this.update(cx, |this, cx| {
                if this.toast_seq == seq {
                    this.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn set_theme(&mut self, mode: theme::Mode, window: &mut Window, cx: &mut Context<Self>) {
        let t = theme::get(cx).with_mode(mode);
        cx.set_global(t);
        window.refresh();
        self.live(None, cx, move |e| e.set_theme(mode).map(|_| String::new()));
        cx.notify();
    }

    // ---------------------------------------------------------------------------------------
    // Tweaks (Boost)

    /// Why a row cannot be changed right now (shown under it, control disabled).
    pub fn tweak_lock(&self, id: &str) -> Option<String> {
        let row = self.model.tweak(id)?;
        if let Some(r) = row.unavailable() {
            return Some(r.to_string());
        }
        if self.model.game.running && row.info.category == Category::Graphics {
            return Some("Locked while the game runs.".into());
        }
        if self.model.game.running && row.info.category == Category::Assets {
            return Some("Locked while the game runs.".into());
        }
        None
    }

    pub fn toggle_tweak(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let Some(row) = self.model.tweak(id) else { return };
        if row.on() {
            self.revert_tweak(id, cx);
        } else {
            self.apply_tweak(id, None, cx);
        }
    }

    pub fn slide_tweak(&mut self, id: &'static str, v: i64, phase: SliderPhase, cx: &mut Context<Self>) {
        let Some(row) = self.model.tweak_mut(id) else { return };
        match phase {
            SliderPhase::Preview => {
                if row.preview != Some(v) {
                    row.preview = Some(v);
                    cx.notify();
                }
            }
            SliderPhase::Commit => {
                let had_preview = row.preview.take().is_some();
                let applied = match row.state {
                    TweakState::Value(x) => Some(x),
                    _ => None,
                };
                if applied == Some(v) || (!had_preview && applied.is_none() && Some(v) == row.info.range.map(|r| r.3)) {
                    cx.notify();
                    return;
                }
                self.apply_tweak(id, Some(v), cx);
            }
        }
    }

    pub fn apply_tweak(&mut self, id: &'static str, value: Option<i64>, cx: &mut Context<Self>) {
        if self.engine.is_some() {
            let title = self.model.tweak(id).map(|r| r.info.title).unwrap_or(id);
            self.live(Some(id), cx, move |e| e.apply(id, value).map(|_| format!("{title}: done. You can undo it any time.")));
            return;
        }
        let Some(row) = self.model.tweak_mut(id) else { return };
        if row.unavailable().is_some() {
            return;
        }
        row.state = match (value, row.info.range) {
            (Some(v), _) => TweakState::Value(v),
            (None, Some(r)) => TweakState::Value(r.3),
            (None, None) => TweakState::On,
        };
        row.undo = true;
        let (title, icon) = (row.info.title.to_string(), row.info.icon.to_string());
        if !self.model.history.iter().any(|h| h.tweak == id) {
            self.model.history.insert(
                0,
                HistoryRow {
                    tweak: id.into(),
                    title,
                    icon,
                    when: "Just now".into(),
                    build: self.model.game.build.clone().unwrap_or_default(),
                    changes: vec!["Registry: original value saved".into()],
                },
            );
        }
        cx.notify();
    }

    /// Undo one journal entry (tweak, effect, option, patch, launch options).
    pub fn revert_tweak(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.engine.is_some() {
            let id_owned = id.to_string();
            let busy = self.model.tweak(id).map(|r| r.info.id);
            self.live(busy, cx, move |e| e.revert(&id_owned).map(|_| "Undone. The original values are back.".to_string()));
            return;
        }
        if let Some(row) = self.model.tweak_mut(id) {
            row.state = match row.info.range {
                Some(r) => TweakState::Value(r.3),
                None => TweakState::Off,
            };
            row.undo = false;
        }
        self.model.history.retain(|h| h.tweak != id);
        cx.notify();
    }

    pub fn apply_preset(&mut self, cx: &mut Context<Self>) {
        let todo: Vec<(&'static str, Option<i64>)> = self
            .model
            .preset
            .clone()
            .into_iter()
            .filter(|(id, v)| {
                let Some(row) = self.model.tweak(id) else { return false };
                let done = match (v, &row.state) {
                    (Some(v), TweakState::Value(x)) => *x == *v,
                    (None, TweakState::On) => true,
                    _ => false,
                };
                !done && self.tweak_lock(id).is_none()
            })
            .collect();
        if todo.is_empty() {
            self.show_toast(Tone::Good, "Everything in the preset that can be applied now is already on.", cx);
            return;
        }
        let n = todo.len();
        if self.engine.is_some() {
            // One background job, in order, so the journal sees them one by one.
            self.live(None, cx, move |e| {
                let mut failed = Vec::new();
                for (id, v) in &todo {
                    if let Err(err) = e.apply(id, *v) {
                        failed.push(format!("{id}: {err:#}"));
                    }
                }
                if failed.is_empty() {
                    Ok(format!("Applied {n} tweaks. Each one can be undone from Undo history."))
                } else {
                    anyhow::bail!("Applied {} of {n}. {}", n - failed.len(), failed.join("; "))
                }
            });
            return;
        }
        for (id, v) in todo {
            self.apply_tweak(id, v, cx);
        }
        self.show_toast(Tone::Good, format!("Applied {n} tweaks. Each one can be undone from Undo history."), cx);
    }

    pub fn undo_all(&mut self, cx: &mut Context<Self>) {
        let n = self.model.history.len();
        if n == 0 {
            return;
        }
        if self.engine.is_some() {
            self.live(None, cx, move |e| e.revert_all().map(|_| format!("Undid {n} changes. Everything is back as it was.")));
            return;
        }
        let ids: Vec<String> = self.model.history.iter().map(|h| h.tweak.clone()).collect();
        for id in &ids {
            self.revert_tweak(id, cx);
        }
        self.model.history.clear();
        self.show_toast(Tone::Good, format!("Undid {n} changes. Everything is back as it was."), cx);
    }

    pub fn play(&mut self, cx: &mut Context<Self>) {
        if self.model.demo {
            self.show_toast(Tone::Accent, "Demo mode: the game would start through Steam now.", cx);
        } else {
            self.live(None, cx, |e| e.play().map(|_| "Starting the game through Steam.".to_string()));
        }
    }

    // ---------------------------------------------------------------------------------------
    // Chrome

    fn render_titlebar(&self, t: &Theme) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .h(px(H_TITLEBAR))
            .bg(t.surface)
            .border_b_1()
            .border_color(t.border)
            .child(
                chrome::drag_area()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .h_full()
                    .flex_1()
                    .pl(px(16.))
                    .child(logo(20.))
                    .child(div().text_size(px(T_BODY)).font_weight(FontWeight::SEMIBOLD).text_color(t.text).child("SenseiDE"))
                    .when(self.model.demo, |d| d.child(ui::pill("Demo data", Tone::Accent, t))),
            )
            .child(chrome::window_controls(t))
    }

    fn render_rail(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let item = |p: Page, badge: Option<usize>, cx: &mut Context<Self>| {
            ui::rail_item(SharedString::from(format!("rail-{:?}", p)), p.icon(), p.label(), self.page == p, badge, t, cx.listener(move |this, _, _, cx| this.go(p, cx)))
        };
        let main: Vec<AnyElement> = Page::MAIN.iter().map(|p| item(*p, None, cx).into_any_element()).collect();
        let footer: Vec<AnyElement> = Page::FOOTER
            .iter()
            .map(|p| item(*p, (*p == Page::History).then_some(self.model.history.len()), cx).into_any_element())
            .collect();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(W_RAIL))
            .h_full()
            .bg(t.surface)
            .border_r_1()
            .border_color(t.border)
            .p(px(8.))
            .gap(px(2.))
            .children(main)
            .child(div().flex_1())
            .child(div().h(px(1.)).mx(px(4.)).my(px(6.)).bg(t.border))
            .children(footer)
    }

    fn render_status(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let g = &self.model.game;
        let left = match &g.dir {
            Some(dir) => div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.))
                .min_w(px(0.))
                .flex_1()
                .child(icon("game-controller", 20., t.muted))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w(px(0.))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .child(div().text_size(px(T_BODY)).text_color(t.text).child("Age of Empires II: DE"))
                                .when_some(g.build.clone(), |d, b| d.child(div().text_size(px(T_SMALL)).text_color(t.faint).child(format!("Build {b}")))),
                        )
                        .child(div().text_size(px(T_SMALL)).text_color(t.muted).truncate().child(dir.clone())),
                ),
            None if self.loading => div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.))
                .flex_1()
                .child(icon("game-controller", 20., t.faint))
                .child(div().text_size(px(T_BODY)).text_color(t.muted).child("Looking for the game...")),
            None => div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.))
                .flex_1()
                .child(icon("warning", 20., t.warn))
                .child(div().text_size(px(T_BODY)).text_color(t.text).child("Game not found"))
                .child(Btn::new("choose-dir", Kind::Secondary).label("Choose folder").compact().render(t, cx.listener(|this, _, _, cx| this.go(Page::Settings, cx)))),
        };
        let running = g.running;
        div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(px(16.))
            .h(px(56.))
            .px(px(24.))
            .border_b_1()
            .border_color(t.border)
            .child(left)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(T_SMALL))
                    .text_color(t.muted)
                    .child(ui::dot(if running { t.good } else { t.faint }))
                    .child(match (&self.model.session, running) {
                        (Some(s), _) => s.clone(),
                        (None, true) => "Running".to_string(),
                        (None, false) => "Not running".to_string(),
                    }),
            )
            .child(
                Btn::new("play", Kind::Primary)
                    .icon("play-fill")
                    .label(if running { "Playing" } else { "Play" })
                    .disabled(running || g.dir.is_none() || self.pending > 0)
                    .render(t, cx.listener(|this, _, _, cx| this.play(cx))),
            )
    }
}

impl Focusable for SenseiApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for SenseiApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::get(cx);
        let page = match self.page {
            Page::Boost => self.render_boost(&t, window, cx),
            Page::Effects => self.render_effects(&t, cx),
            Page::Launch => self.render_launch(&t, cx),
            Page::Mods => self.render_mods(&t, window, cx),
            Page::Options => self.render_options(&t, window, cx),
            Page::Patches => self.render_patches(&t, cx),
            Page::Benchmark => self.render_bench(&t, cx),
            Page::History => self.render_history(&t, cx),
            Page::Settings => self.render_settings(&t, window, cx),
        };
        div()
            .key_context("SenseiDE")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.base)
            .font_family(t.font)
            .text_size(px(T_BODY))
            .text_color(t.text)
            .child(self.render_titlebar(&t))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.))
                    .child(self.render_rail(&t, cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .child(self.render_status(&t, cx))
                            .child(
                                div()
                                    .id(SharedString::from(format!("page-{:?}", self.page)))
                                    .flex_1()
                                    .min_h(px(0.))
                                    .overflow_y_scroll()
                                    .child(div().flex().flex_col().gap(px(24.)).px(px(24.)).pt(px(24.)).pb(px(32.)).child(page)),
                            ),
                    ),
            )
            .when_some(self.toast.clone(), |d, (tone, text)| {
                d.child(div().absolute().right(px(24.)).bottom(px(24.)).child(ui::toast(tone, text, &t)))
            })
    }
}
