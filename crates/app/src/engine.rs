//! Live mode: the bridge between the views and sensei-core.
//!
//! [`Engine`] is cheap to clone and `Send`; every method here may touch disk or the registry,
//! so the app only calls them from GPUI's background executor. After each action the app asks
//! for a fresh [`Model`] (`Engine::build`) and swaps it in on the UI thread.

use crate::model::*;
use anyhow::{bail, Context, Result};
use sensei_core::{cleanup, effects, game, launch, mods, profile, tweaks, GameInstall, Journal, Settings, TweakState};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Engine {
    pub game: Option<GameInstall>,
    journal: Arc<Mutex<Journal>>,
    settings: Arc<Mutex<Settings>>,
    detect_error: Option<String>,
    /// Clean up: replays older than this many days are offered.
    cleanup_days: Arc<std::sync::atomic::AtomicU32>,
}

impl Engine {
    /// Opens the journal and settings and finds the game.
    /// Returns the engine and any startup message for a toast.
    /// `detect = false` skips detection (the `--no-game` flag, to show the link dialog).
    pub fn open(detect: bool) -> Result<(Engine, Option<String>)> {
        let journal = Journal::open(None).context("opening the undo log")?;
        let settings = Settings::load(Some(&journal.root)).context("reading settings")?;
        let found = if detect { GameInstall::detect(settings.game_path.as_deref()) } else { Err(anyhow::anyhow!("Game not linked.")) };
        let (game, detect_error) = match found {
            Ok(g) => (Some(g), None),
            Err(e) => (None, Some(format!("{e:#}"))),
        };
        let e = Engine { game, journal: Arc::new(Mutex::new(journal)), settings: Arc::new(Mutex::new(settings)), detect_error, cleanup_days: Arc::new(90.into()) };
        let note: Option<String> = None;
        Ok((e, note))
    }

    fn journal(&self) -> Result<std::sync::MutexGuard<'_, Journal>> {
        self.journal.lock().map_err(|_| anyhow::anyhow!("the undo log is busy"))
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().map(|s| s.clone()).unwrap_or_default()
    }

    fn game(&self) -> Result<&GameInstall> {
        self.game.as_ref().context("Game not found. Choose its folder in Settings.")
    }

    /// Settings may be changed by core (power tweak) or an elevated helper: reread them.
    fn reload_settings(&self) {
        let root = self.journal.lock().map(|j| j.root.clone()).ok();
        if let (Some(root), Ok(mut s)) = (root, self.settings.lock()) {
            if let Ok(n) = Settings::load(Some(&root)) {
                *s = n;
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Reading

    /// Everything the views show. Errors become per-section notes, never a failure.
    pub fn build(&self) -> Model {
        self.reload_settings();
        let settings = self.settings();
        let mut m = Model::empty();
        m.game = GameStatus {
            dir: self.game.as_ref().map(|g| g.dir.display().to_string()),
            build: self.game.as_ref().map(|g| g.build.clone()),
            source: self.game.as_ref().map(|g| g.source.label().to_string()),
            running: GameInstall::is_running(),
            stuck: { let (live, stuck) = sensei_core::game::game_processes(); if live.is_empty() { stuck.first().copied() } else { None } },
        };
        m.notes.game = self.detect_error.clone();
        m.settings = SettingsModel {
            manual_dir: settings.game_path.as_ref().map(|p| p.display().to_string()),
            data_dir: self.journal.lock().map(|j| j.root.display().to_string()).unwrap_or_default(),
            candidates: GameInstall::candidates().into_iter().map(|(s, p)| (s.label().to_string(), p.display().to_string())).collect(),
        };
        m.preset = tweaks::low_end_preset();
        if let Some(g) = self.game.as_ref() {
            use sensei_core::backup;
            let none = backup::Include::default();
            let base = backup::estimate(g, none);
            m.backup.size_profile = base;
            m.backup.size_saves = backup::estimate(g, backup::Include { saves: true, local_mods: false }).saturating_sub(base);
            m.backup.size_local_mods = backup::estimate(g, backup::Include { saves: false, local_mods: true }).saturating_sub(base);
        }
        match sensei_core::backup::list() {
            Ok(list) => {
                m.backup.rows = list
                    .into_iter()
                    .map(|b| BackupRow {
                        path: b.path.display().to_string(),
                        label: b.manifest.label,
                        created: b.manifest.created,
                        build: b.manifest.build,
                        include: b.manifest.include,
                        files: b.manifest.files,
                        bytes: b.bytes,
                    })
                    .collect()
            }
            Err(e) => m.notes.backup = Some(format!("{e:#}")),
        }
        if let Ok(store) = sensei_core::bench::BenchStore::load() {
            m.bench.runs = store.runs;
            m.bench.baseline = store.baseline;
        }
        m.bench.game_scores = sensei_core::gamebench::Scores::load().runs;
        m.bench.game_last = sensei_core::gamebench::last_score();
        let days = self.cleanup_days.load(std::sync::atomic::Ordering::Relaxed);
        m.cleanup = CleanupModel {
            days,
            groups: self
                .game
                .as_ref()
                .map(|g| {
                    cleanup::scan(g, days)
                        .into_iter()
                        .map(|x| CleanGroup { kind: x.kind, count: x.items.len(), bytes: x.bytes, items: x.items.iter().map(|p| p.display().to_string()).collect(), folder: x.folder.map(|f| f.display().to_string()) })
                        .collect()
                })
                .unwrap_or_default(),
        };

        let Ok(mut j) = self.journal() else { return m };
        let active = j.active();
        m.tweaks = tweaks::all()
            .iter()
            .map(|t| {
                let info = t.info();
                let state = match &self.game {
                    Some(g) => t.state(g),
                    None => TweakState::Unavailable("Game not found. Choose its folder in Settings.".into()),
                };
                let undo = active.iter().any(|a| a == info.id);
                TweakRow { info, state, undo, preview: None, busy: false, resettable: t.can_reset() }
            })
            .collect();
        m.history = j.entries.iter().rev().map(|e| history_row(e)).collect();

        let Some(g) = &self.game else { return m };

        match effects::list(g, &mut j) {
            Ok(list) => {
                m.effects = list
                    .into_iter()
                    .map(|e| EffectRow {
                        id: e.file.clone(),
                        name: e.name,
                        files: e.file,
                        size: e.size,
                        enabled: !e.disabled,
                        has_backup: e.has_backup,
                        selected: false,
                        impact: "",
                    })
                    .collect()
            }
            Err(e) => m.notes.effects = Some(format!("{e:#}")),
        }

        let current = launch::read_launch_options(g);
        let names: Vec<&str> = launch::SWITCHES.iter().map(|s| s.name).collect();
        m.launch = LaunchModel {
            switches: launch::SWITCHES
                .iter()
                .map(|s| SwitchRow {
                    switch: s.name.into(),
                    title: s.title.into(),
                    summary: s.summary.into(),
                    safety: s.safety,
                    enabled: settings.switches.iter().any(|x| x == s.name),
                })
                .collect(),
            other_options: current
                .as_ref()
                .ok()
                .and_then(|o| o.clone())
                .map(|o| o.split_whitespace().filter(|t| !names.iter().any(|n| t.trim_start_matches(['-', '/']).eq_ignore_ascii_case(n))).collect::<Vec<_>>().join(" "))
                .unwrap_or_default(),
            steam_options: current.as_ref().ok().and_then(|o| o.clone()),
            steam_running: game::is_steam_running(),
            saved: j.has(launch::LAUNCH_OPTIONS_TWEAK),
        };
        if let Err(e) = &current {
            m.notes.launch = Some(format!("{e:#}"));
        }

        match mods::list(g) {
            Ok(list) => {
                m.mods = list
                    .iter()
                    .map(|x| ModRow {
                        id: x.path.display().to_string(),
                        name: x.display_name().to_string(),
                        author: x.author.clone().unwrap_or_default(),
                        size: x.size,
                        source: if x.kind == mods::ModKind::Subscribed { ModSource::Subscribed } else { ModSource::Local },
                        selected: false,
                        thumb: crate::thumbs::for_mod(&x.path),
                        enabled: x.enabled,
                    })
                    .collect()
            }
            Err(e) => m.notes.mods = Some(format!("{e:#}")),
        }

        match profile::list_hotkeys(g) {
            Ok(list) => {
                m.hotkeys = list
                    .into_iter()
                    .map(|h| HotkeyProfile { detail: h.file.clone(), name: h.name, file: h.file, active: h.active })
                    .collect()
            }
            Err(e) => m.notes.profile = Some(format!("{e:#}")),
        }
        match profile::read_options(g) {
            Ok(list) => {
                m.options = list
                    .into_iter()
                    .map(|(o, v)| {
                        let (min, max) = o.range();
                        OptionRow {
                            key: o.key().into(),
                            title: o.title().into(),
                            summary: String::new(),
                            value: v,
                            min,
                            max,
                            toggle: o.is_toggle(),
                            undo: j.has(&format!("{}{}", profile::AOP_TWEAK_PREFIX, o.key())),
                        }
                    })
                    .collect()
            }
            Err(e) => m.notes.profile = Some(format!("{e:#}")),
        }

        m
    }

    // -----------------------------------------------------------------------------------------
    // Tweaks

    /// Apply (or set) a tweak. Admin tweaks run through an elevated copy of SenseiDE when this
    /// one is not elevated (UAC prompt), then the journal is reloaded from disk.
    pub fn apply(&self, id: &str, value: Option<i64>) -> Result<()> {
        let t = tweaks::by_id(id).with_context(|| format!("unknown tweak {id}"))?;
        if t.info().needs_admin && !sensei_core::is_elevated() {
            let mut args = vec!["--apply".to_string(), id.to_string()];
            if let Some(v) = value {
                args.push(v.to_string());
            }
            run_elevated(&args)?;
            return self.reload_journal();
        }
        let g = self.game()?;
        let mut j = self.journal()?;
        t.apply(g, &mut j, value)?;
        j.save()
    }

    /// Turn off a tweak that was on before SenseiDE touched it, by writing the default.
    pub fn reset(&self, id: &str) -> Result<()> {
        let t = tweaks::by_id(id).with_context(|| format!("unknown tweak {id}"))?;
        let g = self.game()?;
        let j = self.journal()?;
        if j.entry(id).is_some() {
            anyhow::bail!("SenseiDE changed this one: use Undo to put the original back.");
        }
        t.reset(g, &j)
    }

    /// Undo anything in the journal: a tweak, an effect, an option, launch options.
    pub fn revert(&self, id: &str) -> Result<()> {
        if let Some(t) = tweaks::by_id(id) {
            if t.info().needs_admin && !sensei_core::is_elevated() {
                run_elevated(&["--revert".to_string(), id.to_string()])?;
                return self.reload_journal();
            }
        }
        let mut j = self.journal()?;
        revert_in(self.game.as_ref(), &mut j, id)?;
        j.save()
    }

    pub fn revert_all(&self) -> Result<()> {
        let g = self.game()?;
        let mut j = self.journal()?;
        // Admin entries need the elevated helper; do the rest here.
        let admin: Vec<String> = j.active().into_iter().filter(|id| tweaks::by_id(id).is_some_and(|t| t.info().needs_admin)).collect();
        if !admin.is_empty() && !sensei_core::is_elevated() {
            drop(j);
            for id in &admin {
                run_elevated(&["--revert".to_string(), id.clone()])?;
            }
            self.reload_journal()?;
            j = self.journal()?;
        }
        let r = tweaks::revert_all(g, &mut j);
        j.save()?;
        r
    }

    fn reload_journal(&self) -> Result<()> {
        let fresh = Journal::open(None)?;
        *self.journal()? = fresh;
        Ok(())
    }

    // -----------------------------------------------------------------------------------------
    // Effects

    pub fn disable_effects(&self, files: &[String]) -> Result<()> {
        let g = self.game()?;
        let mut j = self.journal()?;
        effects::disable(g, &mut j, files)?;
        j.save()
    }

    pub fn restore_effects(&self, files: Option<&[String]>) -> Result<()> {
        let g = self.game()?;
        let mut j = self.journal()?;
        match files {
            Some(f) => effects::restore(g, &mut j, f)?,
            None => effects::restore_all(g, &mut j)?,
        }
        j.save()
    }

    // -----------------------------------------------------------------------------------------
    // Launch

    pub fn set_savings_collapsed(&self, v: bool) -> Result<()> {
        let mut s = self.settings.lock().map_err(|_| anyhow::anyhow!("settings busy"))?;
        s.savings_collapsed = v;
        s.save()
    }

    pub fn set_switch(&self, name: &str, on: bool) -> Result<()> {
        let mut s = self.settings.lock().map_err(|_| anyhow::anyhow!("settings busy"))?;
        s.switches.retain(|x| x != name);
        if on {
            s.switches.push(name.to_string());
        }
        s.save()
    }

    /// Writes our switches plus the user's own options into Steam's LaunchOptions.
    pub fn write_launch_options(&self, own: &str) -> Result<()> {
        let g = self.game()?;
        let mut line = launch::command_line(&self.settings().switches);
        if !own.trim().is_empty() {
            line = format!("{line} {}", own.trim()).trim().to_string();
        }
        let mut j = self.journal()?;
        launch::write_launch_options(g, &mut j, &line)?;
        j.save()
    }

    pub fn play(&self) -> Result<()> {
        launch::play(self.game()?, &self.settings().switches)
    }

    /// Faster game start: reads the game's startup files so Windows caches them. `None` when
    /// it would not help or fit now (SSD, too little free memory, the game already running).
    pub fn preload(&self, background: bool, cancel: &std::sync::atomic::AtomicBool, progress: &sensei_core::preload::Progress) -> Result<Option<sensei_core::preload::Report>> {
        let g = self.game()?;
        if GameInstall::is_running() || sensei_core::preload::skip_reason(g).is_some() {
            return Ok(None);
        }
        sensei_core::preload::warm(g, background, cancel, progress).map(Some)
    }

    // -----------------------------------------------------------------------------------------
    // Mods (selected by folder path)

    fn mods_by_path(&self, paths: &[String]) -> Result<Vec<mods::Mod>> {
        let all = mods::list(self.game()?)?;
        let out: Vec<mods::Mod> = all.into_iter().filter(|m| paths.iter().any(|p| Path::new(p) == m.path)).collect();
        if out.is_empty() {
            bail!("Those mods are no longer there.");
        }
        Ok(out)
    }

    pub fn export_mods(&self, paths: &[String], zip: &Path) -> Result<()> {
        mods::export(&self.mods_by_path(paths)?, zip)
    }

    /// Records the running game for `seconds` once its window is in front. Tries without
    /// admin first; Windows only lets administrators read the graphics event log, so it then
    /// asks (UAC) and records from an elevated copy of SenseiDE. The run is saved.
    pub fn bench_capture(&self, seconds: u32, label: String, tweaks_on: Vec<String>) -> Result<BenchRun> {
        use sensei_core::bench;
        let opts = bench::CaptureOptions { seconds, wait_for_focus_secs: BENCH_FOCUS_WAIT };
        let mut run = match bench::capture(&opts) {
            Ok(r) => r,
            Err(e) if bench::is_needs_admin(&e) => {
                let out = std::env::temp_dir().join(format!("senseide-bench-{}.json", std::process::id()));
                let _ = std::fs::remove_file(&out);
                run_elevated(&["--bench".into(), seconds.to_string(), out.display().to_string()])?;
                let r = bench::read_result_file(&out);
                let _ = std::fs::remove_file(&out);
                r?
            }
            Err(e) => return Err(e),
        };
        run.label = label;
        run.build = self.game.as_ref().map(|g| g.build.clone()).unwrap_or_default();
        run.tweaks_on = tweaks_on;
        let mut store = bench::BenchStore::load()?;
        if store.baseline.is_none() {
            store.baseline = Some(run.id.clone());
        }
        store.runs.push(run.clone());
        store.save()?;
        Ok(run)
    }

    /// Runs the game's own benchmark (starting the game if needed) and saves the score.
    pub fn game_bench(
        &self,
        tweaks_on: Vec<String>,
        cancel: &std::sync::atomic::AtomicBool,
        stage: impl FnMut(sensei_core::gamebench::Stage),
    ) -> Result<sensei_core::gamebench::Score> {
        use sensei_core::gamebench;
        let game = self.game()?;
        let mut switches = self.settings().switches.clone();
        if !switches.iter().any(|s| s.eq_ignore_ascii_case("SKIPINTRO")) {
            switches.push("SKIPINTRO".into());
        }
        let score = gamebench::run(game, || launch::play(game, &switches), cancel, stage)?;
        let s = gamebench::Score { when: sensei_core::util::now_string(), score, tweaks_on };
        let mut all = gamebench::Scores::load();
        all.add(s.clone())?;
        Ok(s)
    }

    pub fn bench_set_baseline(&self, id: &str) -> Result<()> {
        let mut store = sensei_core::bench::BenchStore::load()?;
        store.baseline = Some(id.to_string());
        store.save()
    }

    pub fn bench_delete(&self, id: &str) -> Result<()> {
        let mut store = sensei_core::bench::BenchStore::load()?;
        store.runs.retain(|r| r.id != id);
        if store.baseline.as_deref() == Some(id) {
            store.baseline = store.runs.first().map(|r| r.id.clone());
        }
        store.save()
    }

    pub fn backup_create(&self, inc: sensei_core::backup::Include) -> Result<()> {
        sensei_core::backup::create(self.game()?, "", inc).map(|_| ())
    }

    /// Restores a backup; returns the number of files written.
    pub fn backup_restore(&self, path: &str) -> Result<u64> {
        let p = self.backup_path(path)?;
        sensei_core::backup::restore(self.game()?, &p).map(|(n, _)| n)
    }

    pub fn backup_delete(&self, path: &str) -> Result<()> {
        let p = self.backup_path(path)?;
        mods::recycle(&[p])
    }

    /// Copies a backup zip from elsewhere (another PC) into the backups folder.
    pub fn backup_import(&self, from: &Path) -> Result<()> {
        sensei_core::backup::read_manifest(from)?;
        let dir = sensei_core::backup::backups_dir()?;
        let name = from.file_name().context("no file name")?;
        let mut to = dir.join(name);
        let mut n = 2;
        while to.exists() {
            to = dir.join(format!("{} ({n}).zip", from.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()));
            n += 1;
        }
        std::fs::copy(from, &to).with_context(|| format!("copying {}", from.display()))?;
        Ok(())
    }

    /// Only zips inside the backups folder are restored or deleted from the page.
    fn backup_path(&self, path: &str) -> Result<PathBuf> {
        let p = PathBuf::from(path);
        let dir = sensei_core::backup::backups_dir()?;
        if p.parent().map(|d| d.to_string_lossy().to_lowercase()) != Some(dir.to_string_lossy().to_lowercase()) || !p.is_file() {
            bail!("{} is not in the backups folder", p.display());
        }
        Ok(p)
    }

    pub fn set_cleanup_days(&self, days: u32) {
        self.cleanup_days.store(days, std::sync::atomic::Ordering::Relaxed);
    }

    /// Moves the given items to the Recycle Bin, but only those a fresh scan still finds (so a
    /// stale list can never remove anything else). Returns how many items were moved.
    pub fn clean(&self, items: &[String]) -> Result<usize> {
        let g = self.game()?;
        let days = self.cleanup_days.load(std::sync::atomic::Ordering::Relaxed);
        let fresh: std::collections::HashSet<PathBuf> = cleanup::scan(g, days).into_iter().flat_map(|x| x.items).collect();
        let pick: Vec<PathBuf> = items.iter().map(PathBuf::from).filter(|p| fresh.contains(p)).collect();
        cleanup::clean(&pick)?;
        Ok(pick.len())
    }

    pub fn delete_mods(&self, paths: &[String]) -> Result<()> {
        mods::delete(self.game()?, &self.mods_by_path(paths)?)
    }

    /// Returns how many copies were made and how many were skipped (local mods).
    pub fn offline_copies(&self, paths: &[String]) -> Result<(usize, usize)> {
        let g = self.game()?;
        let list = self.mods_by_path(paths)?;
        let mut made = 0;
        let mut skipped = 0;
        for m in &list {
            if m.kind != mods::ModKind::Subscribed {
                skipped += 1;
                continue;
            }
            mods::make_offline_copy(g, m)?;
            made += 1;
        }
        Ok((made, skipped))
    }

    // -----------------------------------------------------------------------------------------
    // Profile

    pub fn use_hotkeys(&self, file: &str) -> Result<()> {
        let g = self.game()?;
        let mut j = self.journal()?;
        profile::set_active_hotkeys(g, &mut j, file)?;
        j.save()
    }

    pub fn import_hotkeys(&self, src: &Path) -> Result<String> {
        let g = self.game()?;
        let mut j = self.journal()?;
        let name = profile::import_hotkeys(g, &mut j, src)?;
        j.save()?;
        Ok(name)
    }

    pub fn set_option(&self, key: &str, value: i64) -> Result<()> {
        let g = self.game()?;
        let opt = profile::AopOption::ALL.into_iter().find(|o| o.key() == key).context("unknown option")?;
        let mut j = self.journal()?;
        profile::set_option(g, &mut j, opt, value)?;
        j.save()
    }

    // -----------------------------------------------------------------------------------------
    // Settings

    /// Saves (or clears) the manual game folder and detects again. Returns the new engine.
    pub fn set_game_path(&self, path: Option<PathBuf>) -> Result<Engine> {
        if let Some(p) = &path {
            if !p.join(sensei_core::game::EXE).is_file() {
                bail!("That folder has no {}.", sensei_core::game::EXE);
            }
        }
        {
            let mut s = self.settings.lock().map_err(|_| anyhow::anyhow!("settings busy"))?;
            s.game_path = path.clone();
            s.save()?;
        }
        let (game, detect_error) = match GameInstall::detect(path.as_deref()) {
            Ok(g) => (Some(g), None),
            Err(e) => (None, Some(format!("{e:#}"))),
        };
        Ok(Engine { game, journal: self.journal.clone(), settings: self.settings.clone(), detect_error, cleanup_days: self.cleanup_days.clone() })
    }
}

/// Undo one journal id with the right module (shared with the elevated CLI mode).
pub fn revert_in(game: Option<&GameInstall>, j: &mut Journal, id: &str) -> Result<()> {
    let Some(g) = game else { return j.restore(id) };
    if let Some(t) = tweaks::by_id(id) {
        t.revert(g, j)
    } else if let Some(file) = id.strip_prefix(effects::TWEAK_PREFIX) {
        effects::restore(g, j, &[file.to_string()])
    } else {
        j.restore(id)
    }
}

/// `senseide.exe --apply <id> [value]` / `--revert <id>`, run elevated by [`run_elevated`].
/// No window; exit code 0 on success, 1 on failure (message on stderr).
/// How long a benchmark waits for the game window to come to the front.
const BENCH_FOCUS_WAIT: u32 = 120;

pub fn cli(args: &[String]) -> Option<i32> {
    let mode = args.get(1)?.as_str();
    if mode == "--bench" {
        // Elevated benchmark helper: record, write the result (or the error) to the file.
        let seconds = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(60);
        let out = PathBuf::from(args.get(3)?);
        let opts = sensei_core::bench::CaptureOptions { seconds, wait_for_focus_secs: BENCH_FOCUS_WAIT };
        return Some(if sensei_core::bench::capture_to_file(&opts, &out).is_ok() { 0 } else { 1 });
    }
    if mode != "--apply" && mode != "--revert" {
        return None;
    }
    let run = || -> Result<()> {
        let id = args.get(2).context("missing tweak id")?;
        let mut j = Journal::open(None)?;
        let s = Settings::load(Some(&j.root))?;
        let g = GameInstall::detect(s.game_path.as_deref())?;
        if mode == "--apply" {
            let t = tweaks::by_id(id).context("unknown tweak")?;
            let v = args.get(3).and_then(|v| v.parse().ok());
            t.apply(&g, &mut j, v)?;
        } else {
            revert_in(Some(&g), &mut j, id)?;
        }
        j.save()
    };
    Some(match run() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e:#}");
            1
        }
    })
}

/// Runs this exe elevated (UAC "runas") with `args` and waits for it.
fn run_elevated(args: &[String]) -> Result<()> {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let exe = std::env::current_exe()?;
    let params = args.iter().map(|a| format!("\"{a}\"")).collect::<Vec<_>>().join(" ");
    let (verb, file, params) = (wide("runas"), wide(&exe.display().to_string()), wide(&params));
    // SAFETY: plain Win32 call with valid, NUL-terminated buffers that outlive it.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = params.as_ptr();
        info.nShow = 0;
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            bail!("Administrator rights were not granted.");
        }
        let ok = WaitForSingleObject(info.hProcess, INFINITE) == WAIT_OBJECT_0;
        let mut code = 1u32;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        if !ok || code != 0 {
            bail!("The administrator step failed (code {code}).");
        }
    }
    Ok(())
}

fn history_row(e: &sensei_core::journal::Entry) -> HistoryRow {
    let id = e.tweak.as_str();
    let (title, icon) = if let Some(t) = tweaks::by_id(id) {
        let i = t.info();
        (i.title.to_string(), i.icon.to_string())
    } else if let Some(f) = id.strip_prefix(effects::TWEAK_PREFIX) {
        (format!("Effect hidden: {}", effects::nice_name(f)), "sparkle".into())
    } else if let Some(k) = id.strip_prefix(profile::AOP_TWEAK_PREFIX) {
        let t = profile::AopOption::ALL.iter().find(|o| o.key() == k).map(|o| o.title()).unwrap_or(k);
        (format!("Game option: {t}"), "sliders".into())
    } else if let Some(p) = id.strip_prefix("patch/") {
        (format!("Old patch: {p}"), "wrench".into())
    } else if id == launch::LAUNCH_OPTIONS_TWEAK {
        ("Steam launch options".into(), "rocket".into())
    } else if id == profile::HOTKEYS_TWEAK {
        ("Hotkey profile".into(), "keyboard".into())
    } else {
        (id.to_string(), "sliders".into())
    };
    HistoryRow { tweak: e.tweak.clone(), title, icon, when: e.when.clone(), build: e.build.clone(), changes: e.saved.iter().map(describe).collect() }
}

fn describe(s: &sensei_core::journal::Saved) -> String {
    use sensei_core::journal::{RegData, Saved};
    match s {
        Saved::Reg { name, original, .. } => match original {
            None => format!("Registry: {name} did not exist"),
            Some(RegData::Dword(v)) => format!("Registry: {name} was {v}"),
            Some(RegData::Qword(v)) => format!("Registry: {name} was {v}"),
            Some(RegData::Sz(v)) => format!("Registry: {name} was \"{v}\""),
            Some(RegData::Binary(b)) => format!("Registry: {name} was {} bytes", b.len()),
            #[allow(unreachable_patterns)]
            Some(_) => format!("Registry: {name} (original saved)"),
        },
        Saved::File { path, backup, .. } => {
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if backup.is_some() {
                format!("File: {name} (backed up)")
            } else {
                format!("File: {name} (did not exist)")
            }
        }
        Saved::Note { key, .. } => {
            if key.starts_with("created_key:") {
                "Registry: key created by SenseiDE".into()
            } else {
                format!("Saved: {key}")
            }
        }
    }
}
