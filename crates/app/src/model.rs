//! View-models: plain data the views render. Nothing here touches the PC.
//!
//! Boost is built from sensei-core's real contract ([`TweakInfo`] / [`TweakState`]). The other
//! sections use placeholder types shaped after the rewrite plan; `--demo` fills everything
//! with mock data so the UI can be worked on before the engine lands. Each type says which
//! sensei-core module is expected to feed it.

use sensei_core::{Safety, TweakInfo, TweakState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Boost,
    Effects,
    Launch,
    Mods,
    Options,
    Benchmark,
    Slowdowns,
    Ping,
    Cleanup,
    Backup,
    History,
    Settings,
}

impl Page {
    pub const MAIN: [Page; 10] =
        [Page::Boost, Page::Effects, Page::Launch, Page::Mods, Page::Options, Page::Benchmark, Page::Slowdowns, Page::Ping, Page::Cleanup, Page::Backup];
    pub const FOOTER: [Page; 2] = [Page::History, Page::Settings];

    pub fn parse(s: &str) -> Option<Page> {
        Some(match s {
            "boost" => Page::Boost,
            "effects" => Page::Effects,
            "launch" => Page::Launch,
            "mods" => Page::Mods,
            "options" => Page::Options,
            "benchmark" => Page::Benchmark,
            "slowdowns" => Page::Slowdowns,
            "ping" => Page::Ping,
            "cleanup" => Page::Cleanup,
            "backup" => Page::Backup,
            "history" => Page::History,
            "settings" => Page::Settings,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Page::Boost => "Boost",
            Page::Effects => "Effects",
            Page::Launch => "Launch",
            Page::Mods => "Mods",
            Page::Options => "Hotkeys & Options",
            Page::Benchmark => "Benchmark",
            Page::Slowdowns => "Slowdowns",
            Page::Ping => "Ping",
            Page::Cleanup => "Clean up",
            Page::Backup => "Backup",
            Page::History => "Undo history",
            Page::Settings => "Settings",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Page::Boost => "gauge",
            Page::Effects => "sparkle",
            Page::Launch => "rocket",
            Page::Mods => "puzzle-piece",
            Page::Options => "keyboard",
            Page::Benchmark => "chart-bar",
            Page::Slowdowns => "pulse",
            Page::Ping => "cell-signal",
            Page::Cleanup => "broom",
            Page::Backup => "hard-drives",
            Page::History => "clock-counter-clockwise",
            Page::Settings => "gear",
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Game status strip. Fed by `sensei_core::GameInstall::detect` + `GameInstall::is_running`.

#[derive(Clone, Debug, Default)]
pub struct GameStatus {
    /// None = not found (the strip offers "Choose folder").
    pub dir: Option<String>,
    pub build: Option<String>,
    /// "Steam", "Xbox / Microsoft Store" or "Linked folder".
    pub source: Option<String>,
    pub running: bool,
    /// The game was closed but its process is stuck in memory (no window): its pid.
    pub stuck: Option<u32>,
}

// ---------------------------------------------------------------------------------------------
// Boost. Fed by `sensei_core::tweaks::all()` (info + state), `Journal::active()` (undo
// availability) and `tweaks::low_end_preset()`.

#[derive(Clone, Debug)]
pub struct TweakRow {
    pub info: TweakInfo,
    pub state: TweakState,
    /// The journal has an entry for this id: show the per-row undo button.
    pub undo: bool,
    /// Slider value shown while dragging, before it is committed.
    pub preview: Option<i64>,
    /// An apply/revert is running for this row.
    pub busy: bool,
    /// Core knows the default to put back, so a tweak that was on before SenseiDE can be
    /// turned off (see [`sensei_core::Tweak::reset`]).
    pub resettable: bool,
}

impl TweakRow {
    /// Toggles: the state says On. Value tweaks: SenseiDE has set a value (journal entry).
    pub fn on(&self) -> bool {
        match self.state {
            TweakState::On | TweakState::Partial(_) => true,
            TweakState::Value(_) => self.undo,
            _ => false,
        }
    }

    /// On already, but not by SenseiDE (nothing to undo): the toggle cannot turn it off.
    pub fn preexisting(&self) -> bool {
        self.info.range.is_none() && matches!(self.state, TweakState::On) && !self.undo
    }

    /// Current slider value (preview while dragging, else the state, else the default).
    pub fn value(&self) -> i64 {
        let def = self.info.range.map(|r| r.3).unwrap_or(0);
        self.preview.unwrap_or(match self.state {
            TweakState::Value(v) => v,
            _ => def,
        })
    }

    pub fn unavailable(&self) -> Option<&str> {
        match &self.state {
            TweakState::Unavailable(r) => Some(r),
            _ => None,
        }
    }

    pub fn online_safe(&self) -> bool {
        matches!(self.info.safety, Safety::RenderOnly | Safety::SystemOnly)
    }
}

// ---------------------------------------------------------------------------------------------
// Effects. Fed by `sensei_core::effects` (list particle atlases, disable, restore per build).

#[derive(Clone, Debug)]
pub struct EffectRow {
    pub id: String,
    pub name: String,
    /// Atlas file(s), shown under the name.
    pub files: String,
    pub size: u64,
    /// True = the effect is drawn (game default). Turning it off swaps in an empty atlas.
    pub enabled: bool,
    pub has_backup: bool,
    /// Checked for "Hide selected".
    pub selected: bool,
    /// Expected impact badge; empty = no badge.
    pub impact: &'static str,
}

// ---------------------------------------------------------------------------------------------
// Launch. Fed by `sensei_core::launch` (switches that still work in retail; LaunchOptions in localconfig.vdf).

#[derive(Clone, Debug)]
pub struct SwitchRow {
    /// The switch as passed on the command line, e.g. "SKIPINTRO".
    pub switch: String,
    pub title: String,
    pub summary: String,
    pub safety: Safety,
    pub enabled: bool,
}

#[derive(Clone, Debug, Default)]
pub struct LaunchModel {
    pub switches: Vec<SwitchRow>,
    /// Options in Steam that SenseiDE did not add (kept as they are).
    pub other_options: String,
    /// What Steam has now (None = nothing set).
    pub steam_options: Option<String>,
    /// Steam must be closed to write localconfig.vdf.
    pub steam_running: bool,
    /// SenseiDE has written LaunchOptions before (undo available).
    pub saved: bool,
}

impl LaunchModel {
    /// The LaunchOptions string Steam will get.
    pub fn preview(&self) -> String {
        let mut parts: Vec<String> = self.switches.iter().filter(|s| s.enabled).map(|s| s.switch.clone()).collect();
        if !self.other_options.trim().is_empty() {
            parts.push(self.other_options.trim().to_string());
        }
        parts.join(" ")
    }
}

// ---------------------------------------------------------------------------------------------
// Mods. Fed by `sensei_core::mods` (subscribed + local mods; export zip, offline copy, delete
// to Recycle Bin).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModSource {
    Subscribed,
    Local,
}

#[derive(Clone, Debug)]
pub struct ModRow {
    pub id: String,
    pub name: String,
    pub author: String,
    pub size: u64,
    pub source: ModSource,
    pub selected: bool,
    /// Downscaled thumbnail from the mod folder.
    pub thumb: Option<std::sync::Arc<gpui::Image>>,
    /// Turned off in the game's mod manager (None = the game has no entry).
    pub enabled: Option<bool>,
}

// ---------------------------------------------------------------------------------------------
// Clean up. Fed by `sensei_core::cleanup` (crash dumps, old logs and replays).

#[derive(Clone, Debug)]
pub struct CleanGroup {
    pub kind: sensei_core::cleanup::Kind,
    pub count: usize,
    pub bytes: u64,
    /// Full paths, as found by the last scan.
    pub items: Vec<String>,
    /// The folder they live in (the "Open" button), if it exists.
    pub folder: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct CleanupModel {
    /// Replays older than this many days count as old.
    pub days: u32,
    pub groups: Vec<CleanGroup>,
}

impl CleanupModel {
    pub fn total(&self) -> u64 {
        self.groups.iter().map(|g| g.bytes).sum()
    }
}

// ---------------------------------------------------------------------------------------------
// Backup. Fed by `sensei_core::backup` (profile zips in %APPDATA%\SenseiDE\backups).

pub use sensei_core::backup::Include;

#[derive(Clone, Debug)]
pub struct BackupRow {
    pub path: String,
    pub label: String,
    pub created: String,
    pub build: String,
    pub include: Include,
    pub files: u64,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default)]
pub struct BackupModel {
    /// What the next backup includes (the page's switches).
    pub include: Include,
    /// Sizes on disk: the profile itself, saved games/replays, local mods.
    pub size_profile: u64,
    pub size_saves: u64,
    pub size_local_mods: u64,
    /// Newest first.
    pub rows: Vec<BackupRow>,
    /// Backup waiting for the "Restore?" confirmation.
    pub confirm_restore: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// Hotkeys & Options. Fed by `sensei_core::profile` (Player.nfp hotkey profiles,
// AdditionalOptions.aop toggles; Category::Gameplay tweaks).

#[derive(Clone, Debug)]
pub struct HotkeyProfile {
    pub name: String,
    pub detail: String,
    /// File name in the profile folder (what core switches to).
    pub file: String,
    pub active: bool,
}

/// One AdditionalOptions.aop record. `toggle` = 0/1; otherwise `min..=max` (segmented when
/// the range is small, slider when large).
#[derive(Clone, Debug)]
pub struct OptionRow {
    pub key: String,
    pub title: String,
    pub summary: String,
    /// None = the file lacks this record (start the game once).
    pub value: Option<i64>,
    pub min: i64,
    pub max: i64,
    pub toggle: bool,
    pub undo: bool,
}

// ---------------------------------------------------------------------------------------------
// Benchmark. Fed by `sensei_core::bench` (frame times of the running game, saved runs).

pub use sensei_core::bench::BenchRun;

#[derive(Clone, Debug, Default)]
pub struct BenchModel {
    /// Seconds to record (30, 60 or 120).
    pub seconds: u32,
    /// A recording is in progress.
    pub recording: bool,
    /// Saved runs, newest last.
    pub runs: Vec<BenchRun>,
    /// Run id used as "before" in the comparison.
    pub baseline: Option<String>,
    /// Scores from the game's own benchmark, newest last.
    pub game_scores: Vec<GameScore>,
    /// The score the game has stored (also set when it was run from the game itself).
    pub game_last: Option<f64>,
}

pub use sensei_core::gamebench::Score as GameScore;

impl BenchModel {
    pub fn baseline_run(&self) -> Option<&BenchRun> {
        self.baseline.as_ref().and_then(|id| self.runs.iter().find(|r| &r.id == id))
    }
}

// ---------------------------------------------------------------------------------------------
// Undo history. Fed by `sensei_core::Journal` (`entries`), titles from `tweaks::all()`.

#[derive(Clone, Debug)]
pub struct HistoryRow {
    pub tweak: String,
    pub title: String,
    pub icon: String,
    pub when: String,
    pub build: String,
    /// One plain line per saved item ("Registry: RenderScale was 100").
    pub changes: Vec<String>,
}

// ---------------------------------------------------------------------------------------------
// Settings (app-side, saved by the app).

#[derive(Clone, Debug, Default)]
pub struct SettingsModel {
    pub manual_dir: Option<String>,
    pub data_dir: String,
    /// Installs core can see: (source label, folder).
    pub candidates: Vec<(String, String)>,
}

// ---------------------------------------------------------------------------------------------

/// Per-section problems reported by core (shown as a notice on that page).
#[derive(Clone, Debug, Default)]
pub struct SectionNotes {
    pub game: Option<String>,
    pub effects: Option<String>,
    pub launch: Option<String>,
    pub mods: Option<String>,
    pub profile: Option<String>,
    pub backup: Option<String>,
}

pub struct Model {
    pub demo: bool,
    pub notes: SectionNotes,
    /// Watcher summary while the game runs ("High priority · Performance plan").
    pub session: Option<String>,
    pub game: GameStatus,
    pub tweaks: Vec<TweakRow>,
    pub preset: Vec<(&'static str, Option<i64>)>,
    pub effects: Vec<EffectRow>,
    pub launch: LaunchModel,
    pub mods: Vec<ModRow>,
    pub hotkeys: Vec<HotkeyProfile>,
    pub options: Vec<OptionRow>,
    pub bench: BenchModel,
    pub cleanup: CleanupModel,
    pub backup: BackupModel,
    pub history: Vec<HistoryRow>,
    pub settings: SettingsModel,
}

impl Model {
    /// Empty model for live mode; the engine fills what it supports.
    pub fn empty() -> Self {
        Self {
            demo: false,
            notes: SectionNotes::default(),
            session: None,
            game: GameStatus::default(),
            tweaks: vec![],
            preset: vec![],
            effects: vec![],
            launch: LaunchModel::default(),
            mods: vec![],
            hotkeys: vec![],
            options: vec![],
            bench: BenchModel { seconds: 60, ..Default::default() },
            cleanup: CleanupModel { days: 90, groups: vec![] },
            backup: BackupModel::default(),
            history: vec![],
            settings: SettingsModel::default(),
        }
    }

    pub fn tweak(&self, id: &str) -> Option<&TweakRow> {
        self.tweaks.iter().find(|r| r.info.id == id)
    }
    pub fn tweak_mut(&mut self, id: &str) -> Option<&mut TweakRow> {
        self.tweaks.iter_mut().find(|r| r.info.id == id)
    }
}

pub fn format_size(bytes: u64) -> String {
    const MB: f64 = 1024. * 1024.;
    let b = bytes as f64;
    if b >= 1024. * MB {
        format!("{:.1} GB", b / (1024. * MB))
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.0} KB", (b / 1024.).max(1.))
    }
}

// =============================================================================================
// Demo data (`--demo`).

impl Model {
    pub fn demo() -> Self {
        use Safety::*;
        use TweakState::*;
        // The real catalogue, so demo mode shows the same tweaks and wording as live mode.
        use sensei_core::tweaks::ids;
        let tweaks: Vec<TweakRow> = sensei_core::tweaks::all()
            .iter()
            .map(|t| {
                let info = t.info();
                let (state, undo) = match info.id {
                    ids::RENDER_SCALE => (Value(75), true),
                    ids::FPS_CAP => (Value(120), false),
                    ids::GPU_HIGH_PERF | ids::GAME_DVR_OFF | ids::PARTICLES_OFF | ids::WATER_3D_OFF => (On, true),
                    ids::GAME_MODE_ON => (On, false),
                    ids::WINDOWED_OPT => (Unavailable("Needs Windows 11.".into()), false),
                    _ => (if info.range.is_some() { Value(info.range.map(|r| r.1).unwrap_or(0)) } else { Off }, false),
                };
                TweakRow { info, state, undo, preview: None, busy: false, resettable: t.can_reset() }
            })
            .collect();
        let preset = sensei_core::tweaks::low_end_preset();
        let effects = [
            ("blood", "Blood splatter", "drop", "blood_atlas.json", true, "Low"),
            ("fire", "Building fire", "flame", "fire_large.json, fire_small.json", false, "High"),
            ("smoke", "Smoke plumes", "wind", "smoke_atlas.json", false, "High"),
            ("dust", "Dust clouds", "wind", "dust_atlas.json", true, "Medium"),
            ("debris", "Building debris", "stack", "debris_atlas.json", true, "Medium"),
            ("arrows", "Arrow trails", "cursor", "projectile_trails.json", true, "Low"),
            ("splash", "Water splashes", "waves", "water_splash.json", true, "Low"),
            ("leaves", "Falling leaves", "sparkle", "leaves_atlas.json", false, "Low"),
        ]
        .into_iter()
        .map(|(id, name, _icon, files, enabled, impact)| EffectRow {
            id: id.into(),
            name: name.into(),
            files: files.into(),
            size: 180_000 + name.len() as u64 * 41_000,
            enabled,
            has_backup: !enabled,
            selected: false,
            impact,
        })
        .collect();
        let sw = |switch: &str, title: &str, summary: &str, safety, enabled| SwitchRow {
            switch: switch.into(),
            title: title.into(),
            summary: summary.into(),
            safety,
            enabled,
        };
        let launch = LaunchModel {
            switches: vec![
                sw("SKIPINTRO", "Skip intro", "Start at the main menu.", RenderOnly, true),
                sw("NOVSYNC", "VSync off", "Uncapped frame rate; may tear on some screens.", RenderOnly, false),
                sw("NOTERRAINSOUND", "No terrain sounds", "Skips footstep and terrain audio.", RenderOnly, false),
                sw("NOFOOTPRINTS", "No footprints", "Units leave no tracks on the ground.", RenderOnly, true),
                sw("LOGFPS", "Log frame rate", "Writes frame times to the log folder (used by Benchmark).", RenderOnly, false),
                sw("FORCE_SINGLE_UPDATE_PER_RENDER", "Single update per frame", "Changes how updates are scheduled. Not cleared for multiplayer.", OfflineOnly, false),
            ],
            other_options: "-dev".into(),
            steam_options: Some("SKIPINTRO -dev".into()),
            steam_running: true,
            saved: false,
        };
        let m = |id: &str, name: &str, author: &str, mb: f64, source| ModRow {
            id: id.into(),
            name: name.into(),
            author: author.into(),
            size: (mb * 1024. * 1024.) as u64,
            source,
            selected: false,
            thumb: None,
            enabled: Some(true),
        };
        use ModSource::*;
        let mods = vec![
            m("1822", "Small Trees", "Zetnus", 4.2, Subscribed),
            m("2093", "Grid Overlay", "Mrs. Pirlo", 0.3, Subscribed),
            m("1457", "Bigger Idle Villager Icon", "Fefer", 0.8, Subscribed),
            m("3310", "Clean Fog of War", "Hera", 12.6, Subscribed),
            m("2988", "No Ambient Birds", "SenseiDE", 1.1, Local),
            m("1210", "Anne_HK's Better Graphics", "Anne_HK", 418.0, Subscribed),
            m("4421", "Short Walls Visual", "Zetnus", 2.4, Subscribed),
            m("2711", "Low Resolution Terrain", "Spirit", 96.5, Local),
            m("3055", "Visible Gaia Resources", "Memb", 6.7, Subscribed),
            m("1988", "Dark Age Starting Music Only", "DS", 54.3, Subscribed),
            m("5102", "Simple Projectiles", "Viper", 3.9, Local),
        ];
        let hotkeys = vec![
            HotkeyProfile { name: "Default".into(), detail: "Default.hkp".into(), file: "Default.hkp".into(), active: false },
            HotkeyProfile { name: "Grid".into(), detail: "Grid.hkp".into(), file: "Grid.hkp".into(), active: true },
            HotkeyProfile { name: "Classic HD".into(), detail: "Classic HD.hkp".into(), file: "Classic HD.hkp".into(), active: false },
        ];
        let o = |key: &str, title: &str, value, max, undo| OptionRow { key: key.into(), title: title.into(), summary: String::new(), value: Some(value), min: 0, max, toggle: max == 1, undo };
        let options = vec![
            o("ZoomToCursor", "Zoom toward the cursor", 1, 1, false),
            o("Default Zoom", "Default zoom level", 60, 100, false),
            o("Health Bar Visibility", "Health bar visibility", 1, 2, true),
            o("Health Bars", "Health bars", 1, 1, false),
            o("VillagerDoubleClick", "Double-click selects all villagers", 0, 1, false),
            o("Deleting Objects Warnings", "Confirm before deleting a castle or town center", 1, 1, false),
        ];
        let run = |id: &str, label: &str, when: &str, fps: f64, low: f64, cpu: f64, ram: f64| BenchRun {
            id: id.into(),
            label: label.into(),
            when: when.into(),
            build: "101.103.57257.0".into(),
            seconds: 60.,
            frames: (fps * 60.) as u64,
            avg_fps: fps,
            low_1pct_fps: low,
            avg_frame_ms: 1000. / fps,
            p99_frame_ms: 1000. / low,
            max_frame_ms: 1000. / low * 1.6,
            cpu_pct: cpu,
            peak_ram_mb: ram,
            tweaks_on: vec![],
        };
        let bench = BenchModel {
            seconds: 60,
            recording: false,
            runs: vec![
                run("a", "Before tweaks", "2026-11-28T21:14", 67.6, 41.0, 96.0, 3120.),
                run("b", "Render scale 75", "2026-11-28T21:31", 79.4, 49.0, 88.0, 3010.),
                run("c", "Recommended preset", "2026-11-29T18:02", 89.3, 58.0, 71.0, 2240.),
            ],
            baseline: Some("a".into()),
            game_scores: vec![
                GameScore { when: "2026-11-28T21:10:00+01:00".into(), score: 1048.6, tweaks_on: vec![] },
                GameScore { when: "2026-11-29T18:05:00+01:00".into(), score: 1238.7, tweaks_on: vec!["Frame rate cap".into(), "Render scale".into(), "Anti-aliasing off".into()] },
            ],
            game_last: Some(1238.7),
        };
        let h = |tweak: &str, title: &str, icon: &str, when: &str, changes: &[&str]| HistoryRow {
            tweak: tweak.into(),
            title: title.into(),
            icon: icon.into(),
            when: when.into(),
            build: "101.103.57257.0".into(),
            changes: changes.iter().map(|s| s.to_string()).collect(),
        };
        let history = vec![
            h("particles_off", "Particles off", "sparkle", "29 Nov, 18:00", &["File: particles\\fire_large.json (backed up)", "File: particles\\smoke_atlas.json (backed up)", "File: particles\\dust_atlas.json (backed up)"]),
            h("render_scale", "Render scale", "frame-corners", "28 Nov, 21:20", &["Registry: RenderScale was 100"]),
            h("water_3d_off", "3D water off", "waves", "28 Nov, 21:20", &["Registry: WaterQuality was 2", "Registry: ShoreWaves was 1"]),
            h("gpu_high_perf", "Use the fast GPU", "monitor", "28 Nov, 21:12", &["Registry: GpuPreference did not exist"]),
            h("game_dvr_off", "Game DVR off", "film-strip", "28 Nov, 21:12", &["Registry: AppCaptureEnabled was 1", "Registry: GameDVR_Enabled was 1"]),
        ];
        Self {
            demo: true,
            notes: SectionNotes::default(),
            session: None,
            game: GameStatus {
                dir: Some("C:\\Program Files (x86)\\Steam\\steamapps\\common\\AoE2DE".into()),
                build: Some("101.103.57257.0".into()),
                source: Some("Steam".into()),
                running: false,
                stuck: None,
            },
            tweaks,
            preset,
            effects,
            launch,
            mods,
            hotkeys,
            options,
            bench,
            cleanup: {
                use sensei_core::cleanup::Kind;
                let g = |kind, count, mb: f64| CleanGroup { kind, count, bytes: (mb * 1024. * 1024.) as u64, items: vec![], folder: None };
                CleanupModel { days: 90, groups: vec![g(Kind::OldReplays, 37, 61.4), g(Kind::CrashDumps, 3, 812.0), g(Kind::CrashReports, 2, 1.3), g(Kind::Logs, 24, 0.4)] }
            },
            backup: BackupModel {
                include: Include::default(),
                size_profile: 64 * 1024,
                size_saves: 14 * 1024 * 1024,
                size_local_mods: 0,
                rows: vec![
                    BackupRow { path: "a".into(), label: "Before reinstall".into(), created: "2026-11-29T18:40".into(), build: "101.103.57257.0".into(), include: Include { saves: true, local_mods: false }, files: 61, bytes: 9_400_000 },
                    BackupRow { path: "b".into(), label: "".into(), created: "2026-11-12T09:05".into(), build: "101.103.54800.0".into(), include: Include::default(), files: 18, bytes: 41_000 },
                ],
                confirm_restore: None,
            },
            history,
            settings: SettingsModel {
                manual_dir: None,
                data_dir: "%APPDATA%\\SenseiDE".into(),
                candidates: vec![("Steam".into(), "C:\\Program Files (x86)\\Steam\\steamapps\\common\\AoE2DE".into())],
            },
        }
    }
}
