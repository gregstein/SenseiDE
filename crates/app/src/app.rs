//! The root view: the indigo navigation column (logo and pages), the banner (the game, its
//! build and Play, over the game's own painting), the current page on seashell, toasts and
//! the "Link Age of Empires II: DE" dialog. All state lives here; pages are `render_*`
//! methods in `views/`. Colours are in [`crate::theme`].
//!
//! Live mode: every call into sensei-core runs on the background executor ([`SenseiApp::live`]),
//! then a fresh model is swapped in. Demo mode (`--demo`) changes the mock model only.
//!
//! Performance: nothing animates and nothing polls faster than every 2 s (game/watcher check
//! in live mode). The window repaints only when state changes or the pointer hovers something.

use crate::chrome;
use crate::engine::Engine;
use crate::icons::logo;
use crate::model::{HistoryRow, Model, Page};
use crate::skin::{self, GameArt, Skin};
use crate::theme::{self, Theme, H_TITLEBAR, T_BODY, T_SMALL, W_RAIL};
use crate::ui::{self, Btn, Kind, SliderPhase, TextInput, Tone};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight, SharedString, Subscription,
    Window,
};
use sensei_core::watcher::{WatchEvent, WatcherHandle};
use sensei_core::{Category, TweakState};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

/// Start-up switches that change where the look and the game come from.
#[derive(Clone, Copy, Default)]
pub struct Flags {
    pub demo: bool,
    /// `--no-game-art`: always use the vector template.
    pub no_art: bool,
    /// `--no-game`: behave as if no install was found (shows the link dialog).
    pub no_game: bool,
}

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
    pub flags: Flags,
    /// Install folder the current game art was loaded from.
    art_for: Option<PathBuf>,
    /// The "Link Age of Empires II: DE" dialog is open.
    pub link_open: bool,
    /// Scroll position of the current page (reset when the page changes).
    pub page_scroll: gpui::ScrollHandle,
    /// Live readings for the Slowdowns and Ping pages.
    pub monitor: crate::monitor::Monitor,
    /// The game's own benchmark while SenseiDE runs it.
    pub game_bench: Option<crate::views::bench::GameBenchJob>,
    /// Faster game start: set to stop a background preload; true while one runs.
    preload_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    preload_running: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Bytes read so far, shown in the banner while the preload runs.
    preload_progress: std::sync::Arc<sensei_core::preload::Progress>,
    /// The last preload read every file: the game will start from memory.
    preload_ready: bool,
    /// Boost page: the savings card is folded (saved in settings).
    pub savings_collapsed: bool,
    _subs: Vec<Subscription>,
}

impl SenseiApp {
    pub fn new(flags: Flags, page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let demo = flags.demo;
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
            flags,
            art_for: None,
            link_open: false,
            page_scroll: gpui::ScrollHandle::new(),
            monitor: crate::monitor::Monitor::new(demo),
            game_bench: None,
            preload_cancel: Default::default(),
            preload_running: Default::default(),
            preload_progress: Default::default(),
            preload_ready: false,
            savings_collapsed: false,
            _subs: subs,
        };
        Self::start_monitor(cx);
        if demo {
            // Demo data, but the real look when the game is installed (read-only).
            if !flags.no_art && !flags.no_game {
                cx.spawn(async move |this, cx| {
                    let found = cx.background_executor().spawn(async { sensei_core::GameInstall::detect(None).ok() }).await;
                    if let Some(g) = found {
                        let _ = this.update(cx, |this, cx| this.load_skin(g.dir, g.build, cx));
                    }
                })
                .detach();
            }
        } else {
            Self::start_live(flags, cx);
        }
        this
    }

    /// Loads the game's UI art and fonts from `dir` off the UI thread, then switches the
    /// skin. Stays on the template when the art is missing.
    pub fn load_skin(&mut self, dir: PathBuf, build: String, cx: &mut Context<Self>) {
        if self.flags.no_art || self.art_for.as_ref() == Some(&dir) {
            return;
        }
        self.art_for = Some(dir.clone());
        cx.spawn(async move |this, cx| {
            let art = cx.background_executor().spawn(async move { GameArt::load(&dir, &build) }).await;
            let _ = this.update(cx, |_, cx| {
                if !art.usable() {
                    return;
                }
                let template = Skin::template(cx);
                let art: &'static GameArt = Box::leak(Box::new(art));
                let t = theme::get(cx).with_skin(Skin { art: Some(art), ..template });
                cx.set_global(t);
                cx.refresh_windows();
                cx.notify();
            });
        })
        .detach();
    }

    /// Back to the vector template (the linked folder is gone or was changed).
    fn drop_skin(&mut self, cx: &mut Context<Self>) {
        if self.art_for.take().is_some() {
            let t = theme::get(cx).with_skin(Skin::template(cx));
            cx.set_global(t);
            cx.refresh_windows();
        }
    }

    /// After the engine (re)detected the game: load its art, or ask to link it.
    pub fn after_detect(&mut self, cx: &mut Context<Self>) {
        let found = self.engine.as_ref().and_then(|e| e.game.as_ref().map(|g| (g.dir.clone(), g.build.clone())));
        match found {
            Some((dir, build)) => {
                self.link_open = false;
                if self.art_for.as_ref() != Some(&dir) {
                    self.drop_skin(cx);
                    self.load_skin(dir, build, cx);
                }
            }
            None => {
                self.drop_skin(cx);
                self.link_open = true;
            }
        }
        cx.notify();
    }

    /// Opens the engine and builds the first model off the UI thread, then starts the watcher
    /// and the 2 s game check.
    fn start_live(flags: Flags, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            // Detection first, so the game's art loads while the model is still being built.
            let opened = cx.background_executor().spawn(async move { Engine::open(!flags.no_game) }).await;
            let engine = match opened {
                Ok((engine, note)) => {
                    let e = engine.clone();
                    let _ = this.update(cx, |this, cx| {
                        this.watcher = Some(sensei_core::watcher::start(&engine.settings()));
                        this.engine = Some(engine);
                        this.after_detect(cx);
                        if let Some(n) = note {
                            this.show_toast(Tone::Warn, n, cx);
                        }
                    });
                    e
                }
                Err(e) => {
                    let _ = this.update(cx, |this, cx| {
                        this.loading = false;
                        this.show_toast(Tone::Bad, format!("SenseiDE could not start its engine: {e:#}"), cx);
                    });
                    return;
                }
            };
            let model = cx.background_executor().spawn(async move { engine.build() }).await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                this.swap_model(model);
                cx.notify();
                Self::watch_game(cx);
                this.savings_collapsed = this.engine.as_ref().is_some_and(|e| e.settings().savings_collapsed);
                if this.engine.as_ref().is_some_and(|e| e.settings().preload_game_files) {
                    this.start_preload(cx);
                }
            });
        })
        .detach();
    }

    /// Every 2 s: is the game running, and what did the watcher do. Repaints only on change.
    fn watch_game(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            // A process that lost its window after closing is "stuck", not playing.
            let (live, stuck) = cx.background_executor().spawn(async { sensei_core::game::game_processes() }).await;
            let running = !live.is_empty() || !stuck.is_empty();
            let stuck = if live.is_empty() { stuck.first().copied() } else { None };
            let alive = this.update(cx, |this, cx| {
                let mut changed = false;
                let mut reload = false;
                let polled = this.watcher.as_ref().map(|w| (w.events(), w.status()));
                if let Some((events, st)) = polled {
                    for ev in events {
                        match ev {
                            WatchEvent::GameStarted { .. } | WatchEvent::GameExited { .. } => reload = true,
                            WatchEvent::Error(e) => this.show_toast(Tone::Warn, e, cx),
                            WatchEvent::RamFreed { mb } if mb > 0 => this.show_toast(Tone::Good, format!("Freed {mb} MB of RAM for the game."), cx),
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
                        if st.calmed > 0 {
                            parts.push("Background calmed");
                        }
                        if st.notifications_muted {
                            parts.push("Notifications muted");
                        }
                        parts.join(" · ")
                    });
                    if session != this.model.session {
                        this.model.session = session;
                        changed = true;
                    }
                }
                if this.model.game.stuck != stuck {
                    this.model.game.stuck = stuck;
                    changed = true;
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
    pub(crate) fn swap_model(&mut self, mut m: Model) {
        for r in &mut m.mods {
            r.selected = self.model.mods.iter().any(|o| o.id == r.id && o.selected);
        }
        for r in &mut m.effects {
            r.selected = self.model.effects.iter().any(|o| o.id == r.id && o.selected);
        }
        m.session = self.model.session.take();
        m.bench.seconds = self.model.bench.seconds;
        m.backup.include = self.model.backup.include;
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
            self.monitor.confirm_close = None;
            self.page_scroll = gpui::ScrollHandle::new();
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
        // Steam rewrites its settings file when it exits, so this one waits until Steam is closed.
        if id == sensei_core::tweaks::ids::STEAM_OVERLAY_OFF && self.model.launch.steam_running && !self.model.demo {
            return Some("Close Steam first: it rewrites this setting when it exits. Then come back here.".into());
        }
        None
    }

    pub fn toggle_tweak(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let Some(row) = self.model.tweak(id) else { return };
        if row.preexisting() {
            self.reset_tweak(id, cx);
        } else if row.on() {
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
            if id == sensei_core::tweaks::ids::FASTER_START {
                self.start_preload(cx);
            }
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

    /// Undo one journal entry (tweak, effect, option, launch options).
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

    /// Turn off a tweak that was already on before SenseiDE (nothing to undo): core writes the
    /// game's or Windows' default.
    pub fn reset_tweak(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.engine.is_some() {
            let title = self.model.tweak(id).map(|r| r.info.title).unwrap_or(id);
            self.live(Some(id), cx, move |e| e.reset(id).map(|_| format!("{title}: turned off, the default is back.")));
            return;
        }
        if let Some(row) = self.model.tweak_mut(id) {
            row.state = TweakState::Off;
        }
        cx.notify();
    }

    pub fn apply_preset(&mut self, cx: &mut Context<Self>) {
        let list = self.model.preset.clone();
        self.apply_list(list, "Everything in the preset that can be applied now is already on.", cx);
    }

    /// Every tweak on the Boost page that does not need administrator rights, sliders at
    /// their recommended value. Tweaks that need administrator stay for the user to turn on
    /// one by one (each one asks Windows).
    pub fn admin_tweaks_left(&self) -> usize {
        self.model.tweaks.iter().filter(|r| r.info.needs_admin && !r.on() && r.unavailable().is_none()).count()
    }

    pub fn apply_all(&mut self, cx: &mut Context<Self>) {
        let list: Vec<(&'static str, Option<i64>)> = self
            .model
            .tweaks
            .iter()
            .filter(|r| !r.info.needs_admin && !r.on() && !r.preexisting() && !sensei_core::tweaks::NOT_IN_APPLY_ALL.contains(&r.info.id))
            .map(|r| (r.info.id, r.info.range.map(|x| x.3)))
            .collect();
        self.apply_list(list, "Every tweak that can be applied now is already on.", cx);
    }

    fn apply_list(&mut self, list: Vec<(&'static str, Option<i64>)>, nothing: &'static str, cx: &mut Context<Self>) {
        let todo: Vec<(&'static str, Option<i64>)> = list
            .into_iter()
            .filter(|(id, v)| {
                let Some(row) = self.model.tweak(id) else { return false };
                if matches!(row.state, TweakState::Unavailable(_)) {
                    return false;
                }
                let done = match (v, &row.state) {
                    (Some(v), TweakState::Value(x)) => *x == *v,
                    (None, TweakState::On) => true,
                    _ => false,
                };
                !done && self.tweak_lock(id).is_none()
            })
            .collect();
        if todo.is_empty() {
            self.show_toast(Tone::Good, nothing, cx);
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
            self.show_toast(Tone::Accent, "Demo mode: the game would start now.", cx);
            return;
        }
        // Faster game start: a preload still running stops first, so the game has the hard drive
        // to itself. What it already read stays in memory and still helps; Play never waits.
        self.preload_cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        self.preload_ready = false;
        self.live(None, cx, |e| e.play().map(|_| "Starting the game.".to_string()));
    }

    /// Faster game start: reads the game's startup files in the background at low disk priority,
    /// so a later start finds them in memory. The banner shows the progress (redrawn twice a
    /// second while it runs) and then "Ready for a faster start".
    fn start_preload(&mut self, cx: &mut Context<Self>) {
        use std::sync::atomic::Ordering;
        let Some(engine) = self.engine.clone() else { return };
        if self.preload_running.swap(true, Ordering::Relaxed) {
            return;
        }
        self.preload_cancel.store(false, Ordering::Relaxed);
        self.preload_ready = false;
        self.preload_progress.done.store(0, Ordering::Relaxed);
        self.preload_progress.total.store(0, Ordering::Relaxed);
        let (cancel, running, progress) = (self.preload_cancel.clone(), self.preload_running.clone(), self.preload_progress.clone());
        // Redraw the banner while it runs.
        let r = running.clone();
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(500)).await;
            let still = r.load(Ordering::Relaxed);
            if this.update(cx, |_, cx| cx.notify()).is_err() || !still {
                break;
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let (c, p) = (cancel.clone(), progress.clone());
            let done = cx.background_executor().spawn(async move { engine.preload(true, &c, &p) }).await;
            running.store(false, Ordering::Relaxed);
            let full = matches!(done, Ok(Some(_))) && !cancel.load(Ordering::Relaxed);
            let _ = this.update(cx, |this, cx| {
                this.preload_ready = full;
                cx.notify();
            });
        })
        .detach();
    }

    /// Banner status for the preload: ("Preparing a faster start", Some(fraction)) while it
    /// runs, ("Ready for a faster start", None) once done, nothing otherwise.
    fn preload_status(&self) -> Option<(String, Option<f32>)> {
        use std::sync::atomic::Ordering;
        if self.preload_running.load(Ordering::Relaxed) && !self.preload_cancel.load(Ordering::Relaxed) {
            let total = self.preload_progress.total.load(Ordering::Relaxed);
            if total == 0 {
                return None; // still checking whether it helps here
            }
            let f = self.preload_progress.fraction();
            return Some((format!("Preparing a faster start  {:.0}%", f * 100.0), Some(f)));
        }
        self.preload_ready.then(|| ("Ready for a faster start".to_string(), None))
    }

    /// Ends a game process that stayed in memory after the game was closed.
    pub fn end_stuck(&mut self, pid: u32, cx: &mut Context<Self>) {
        if self.model.demo {
            self.model.game.stuck = None;
            self.show_toast(Tone::Good, "Ended the stuck game. You can play again.", cx);
            return;
        }
        self.live(None, cx, move |_| {
            sensei_core::game::end_stuck(pid)?;
            Ok("Ended the stuck game. You can play again.".to_string())
        });
    }

    // ---------------------------------------------------------------------------------------
    // Chrome

    fn render_rail(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let item = |p: Page, badge: Option<usize>, cx: &mut Context<Self>| {
            ui::rail_item(SharedString::from(format!("rail-{:?}", p)), p.icon(), p.label(), self.page == p, badge, t, cx.listener(move |this, _, _, cx| this.go(p, cx)))
        };
        let main: Vec<AnyElement> = Page::MAIN.iter().map(|p| item(*p, None, cx).into_any_element()).collect();
        let footer: Vec<AnyElement> = Page::FOOTER
            .iter()
            .map(|p| item(*p, (*p == Page::History).then_some(self.model.history.len()), cx).into_any_element())
            .collect();
        let brand = chrome::drag_area()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.))
            .h(px(64.))
            .px(px(12.))
            .mb(px(14.))
            .child(logo(34.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(17.)).line_height(px(20.)).font_weight(FontWeight::BOLD).text_color(t.on_field).child("SenseiDE"))
                    .child(div().text_size(px(12.)).line_height(px(16.)).text_color(t.on_field_muted).child(if self.model.demo { "Demo data" } else { "AoE2:DE booster" })),
            );
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(W_RAIL))
            .h_full()
            .bg(t.field)
            .px(px(12.))
            .pt(px(10.))
            .pb(px(16.))
            .gap(px(2.))
            .child(brand)
            .children(main)
            .child(chrome::drag_area().flex_1())
            .children(footer)
    }

    /// The banner on top of every page: window controls, the game and its build, and Play,
    /// over the game's own painting (or the flat indigo field until it is linked).
    fn render_banner(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let g = &self.model.game;
        let title = |s: &'static str| {
            div().font_family(t.title_font).font_weight(FontWeight::SEMIBOLD).text_size(px(24.)).line_height(px(30.)).text_color(t.on_field).child(s)
        };
        let left = match &g.dir {
            Some(dir) => {
                let mut sub = Vec::new();
                if let Some(b) = &g.build {
                    sub.push(format!("Build {b}"));
                }
                if let Some(s) = &g.source {
                    sub.push(s.clone());
                }
                sub.push(dir.clone());
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .min_w(px(0.))
                    .flex_1()
                    .child(title("Age of Empires II: DE"))
                    .child(div().text_size(px(T_SMALL)).text_color(t.on_field_muted).truncate().child(sub.join("  ·  ")))
            }
            None if self.loading => div()
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .child(div().text_size(px(T_BODY + 1.)).text_color(t.on_field_muted).child("Looking for the game...")),
            None => div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(20.))
                .flex_1()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(title("Game not linked"))
                        .child(div().text_size(px(T_SMALL)).text_color(t.on_field_muted).child("Steam, Xbox app and Microsoft Store installs all work.")),
                )
                .child(chrome::no_drag(Btn::new("link-game", Kind::Secondary).on_dark().label("Link game").render(t, cx.listener(|this, _, _, cx| {
                    this.link_open = true;
                    cx.notify();
                })))),
        };
        let stuck = g.stuck;
        let running = g.running && stuck.is_none();
        let live: gpui::Hsla = gpui::rgb(0x6FD39B).into();
        let stuck_color: gpui::Hsla = t.sun;
        // Faster game start: its progress, or "ready", while the game is not running.
        let preload = if running || stuck.is_some() { None } else { self.preload_status() };
        let ready = matches!(preload, Some((_, None)));
        // While playing, the boosts the watcher applied go in a tooltip: the line stays short so
        // the title and the Play button keep their room.
        let boosts: Vec<&str> = self.model.session.as_deref().map(|s| s.split(" · ").skip(1).collect()).unwrap_or_default();
        let label = match (&self.model.session, running, stuck, &preload) {
            (_, _, Some(_), _) => "Closed, but stuck in memory".to_string(),
            (Some(_), _, _, _) if boosts.is_empty() => "Playing".to_string(),
            (Some(_), _, _, _) => format!("Playing, {} boost{} on", boosts.len(), if boosts.len() == 1 { "" } else { "s" }),
            (None, true, _, _) => "Running".to_string(),
            (None, false, _, Some((p, _))) => p.clone(),
            (None, false, _, None) => "Not running".to_string(),
        };
        let line = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .child(ui::dot(if stuck.is_some() { stuck_color } else if running || ready { live } else { t.on_field.opacity(0.4) }))
            .child(div().min_w(px(0.)).truncate().child(label));
        let mut state = div()
            .id("banner-state")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .max_w(px(300.))
            .gap(px(6.))
            .text_size(px(T_BODY))
            .text_color(if running || ready { t.on_field } else { t.on_field_muted })
            .child(line);
        if let Some((_, Some(frac))) = preload {
            state = state.child(
                div()
                    .relative()
                    .ml(px(16.))
                    .w(px(180.))
                    .h(px(4.))
                    .rounded(px(2.))
                    .bg(t.on_field.opacity(0.15))
                    .child(div().absolute().left_0().top_0().h_full().w(gpui::relative(frac)).rounded(px(2.)).bg(live)),
            );
        }
        if self.model.session.is_some() && !boosts.is_empty() {
            state = state.tooltip(ui::tooltip::tip(format!("While the game runs: {}.", boosts.join(", "))));
        } else if preload.is_some() {
            state = state.tooltip(ui::tooltip::tip(
                "Faster game start: SenseiDE reads the files the game loads before its main menu, so Windows keeps them in spare memory and the game starts from there instead of the hard drive. Press Play any time: it never waits for this.",
            ));
        }
        let action = match stuck {
            // Steam will not start the game while this process exists: offer to end it.
            Some(pid) => Btn::new("end-stuck", Kind::Primary)
                .large()
                .icon("x")
                .label("End it")
                .disabled(self.pending > 0)
                .on_dark()
                .render(t, cx.listener(move |this, _, _, cx| this.end_stuck(pid, cx))),
            None => Btn::new("play", Kind::Primary)
                .large()
                .icon("play-fill")
                .label(if running { "Playing" } else { "Play" })
                .disabled(running || g.dir.is_none() || self.pending > 0)
                .on_dark()
                .render(t, cx.listener(|this, _, _, cx| this.play(cx))),
        };
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .h(px(H_TITLEBAR + 96.))
            .child(skin::banner_ground(t))
            .child(div().relative().flex().flex_row().h(px(H_TITLEBAR)).child(chrome::drag_area().flex_1().h_full()).child(chrome::window_controls(t)))
            .child(
                chrome::drag_area()
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(24.))
                    .flex_1()
                    .px(px(36.))
                    .pb(px(14.))
                    .child(left)
                    .child(state)
                    .child(chrome::no_drag(action)),
            )
    }

    /// "Link Age of Empires II: DE": shown when no install was found. Lists every install
    /// core can see (Steam, Xbox app / Microsoft Store) and offers a folder picker.
    fn render_link_dialog(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let cands = self.model.settings.candidates.clone();
        let busy = self.pending > 0;
        let mut list = div().flex().flex_col();
        if cands.is_empty() {
            list = list.child(div().py(px(10.)).text_size(px(T_BODY)).italic().text_color(t.muted).child("No installs found on this PC. Choose the folder that holds AoE2DE_s.exe."));
        }
        for (i, (label, path)) in cands.iter().enumerate() {
            let p = PathBuf::from(path);
            list = list.child(
                ui::Row::new(label.clone())
                    .first(i == 0)
                    .summary(path.clone())
                    .control(
                        110.,
                        Btn::new(SharedString::from(format!("link-{i}")), Kind::Primary)
                            .label("Use this")
                            .compact()
                            .disabled(busy)
                            .render(t, cx.listener(move |this, _, _, cx| this.set_game_dir(Some(p.clone()), cx))),
                    )
                    .render(t),
            );
        }
        let frame = div()
            .relative()
            .w(px(600.))
            .rounded(px(10.))
            .bg(t.base)
            .shadow(t.popover_shadow())
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .px(px(32.))
                    .pt(px(28.))
                    .pb(px(26.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.))
                            .child(logo(36.))
                            .child(div().font_family(t.title_font).font_weight(FontWeight::SEMIBOLD).text_size(px(22.)).text_color(t.text).child("Link Age of Empires II: DE")),
                    )
                    .child(
                        div()
                            .text_size(px(T_BODY + 1.))
                            .line_height(px(20.))
                            .text_color(t.text)
                            .child("SenseiDE could not find the game. Pick your install below, or choose its folder. Steam and Xbox app / Microsoft Store copies both work."),
                    )
                    .child(ui::list_card(t, vec![list.into_any_element()]))
                    .child(
                        div()
                            .pt(px(10.))
                            .flex()
                            .flex_row()
                            .justify_between()
                            .child(Btn::new("link-later", Kind::Ghost).label("Not now").render(t, cx.listener(|this, _, _, cx| {
                                this.link_open = false;
                                cx.notify();
                            })))
                            .child(Btn::new("link-choose", Kind::Secondary).icon("folder-open").label("Choose folder...").disabled(busy).render(
                                t,
                                cx.listener(|this, _, _, cx| this.choose_game_dir(cx)),
                            )),
                    ),
            );
        div()
            .id("link-dialog")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(t.field.opacity(0.55))
            .occlude()
            .child(frame)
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
            Page::Benchmark => self.render_bench(&t, cx),
            Page::Slowdowns => self.render_slowdowns(&t, cx),
            Page::Ping => self.render_ping(&t, cx),
            Page::Cleanup => self.render_cleanup(&t, cx),
            Page::Backup => self.render_backup(&t, cx),
            Page::History => self.render_history(&t, cx),
            Page::Settings => self.render_settings(&t, window, cx),
        };
        let content = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .child(self.render_banner(&t, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        div()
                            .id(SharedString::from(format!("page-{:?}", self.page)))
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.page_scroll)
                            .child(div().flex().flex_col().gap(px(28.)).px(px(36.)).pt(px(28.)).pb(px(36.)).child(page)),
                    )
                    .children(ui::scrollbar(SharedString::from(format!("bar-{:?}", self.page)), &self.page_scroll, &t)),
            );
        div()
            .key_context("SenseiDE")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_row()
            .bg(t.base)
            .font_family(t.font)
            .text_size(px(T_BODY))
            .text_color(t.text)
            .child(self.render_rail(&t, cx))
            .child(content)
            .when_some(self.toast.clone(), |d, (tone, text)| d.child(div().absolute().right(px(30.)).bottom(px(30.)).child(ui::toast(tone, text, &t))))
            .when(self.link_open && !self.model.demo, |d| d.child(self.render_link_dialog(&t, cx)))
    }
}
