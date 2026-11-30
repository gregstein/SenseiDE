//! View-models: plain data the views render. Nothing here touches the PC.
//!
//! Boost is built from sensei-core's real contract ([`TweakInfo`] / [`TweakState`]). The other
//! sections use placeholder types shaped after the rewrite plan; `--demo` fills everything
//! with mock data so the UI can be worked on before the engine lands. Each type says which
//! sensei-core module is expected to feed it.

use sensei_core::{Category, Safety, TweakInfo, TweakState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Boost,
    Effects,
    Launch,
    Mods,
    Options,
    Patches,
    Benchmark,
    History,
    Settings,
}

impl Page {
    pub const MAIN: [Page; 7] = [Page::Boost, Page::Effects, Page::Launch, Page::Mods, Page::Options, Page::Patches, Page::Benchmark];
    pub const FOOTER: [Page; 2] = [Page::History, Page::Settings];

    pub fn parse(s: &str) -> Option<Page> {
        Some(match s {
            "boost" => Page::Boost,
            "effects" => Page::Effects,
            "launch" => Page::Launch,
            "mods" => Page::Mods,
            "options" => Page::Options,
            "patches" => Page::Patches,
            "benchmark" => Page::Benchmark,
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
            Page::Patches => "Patches",
            Page::Benchmark => "Benchmark",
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
            Page::Patches => "wrench",
            Page::Benchmark => "chart-bar",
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

/// Order and headings of the Boost groups.
pub const BOOST_GROUPS: [(Category, &str); 3] =
    [(Category::Graphics, "Graphics"), (Category::System, "System"), (Category::Assets, "Assets")];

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
// Patches. Fed by `sensei_core::patches` (manifest-driven, per build, auto-revert on update).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatchStatus {
    NotApplied,
    Applied,
    /// A game update changed the target files; the patch was removed.
    Outdated,
    /// The manifest does not list this game build.
    UnsupportedBuild,
}

#[derive(Clone, Debug)]
pub struct PatchRow {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub files: usize,
    pub status: PatchStatus,
    /// Why it is unsupported, from core.
    pub reason: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// Benchmark. Fed by `sensei_core::bench` (RUN_PERFORMANCE_TRACKER on a replay, parsed logs).

#[derive(Clone, Debug)]
pub struct BenchResult {
    pub label: String,
    pub when: String,
    pub build: String,
    pub avg_frame_ms: f32,
    /// 1% low, frames per second.
    pub low_1pct_fps: f32,
    pub cpu_pct: f32,
}

#[derive(Clone, Debug, Default)]
pub struct BenchModel {
    /// False until sensei_core::bench can run (the page shows "Coming soon").
    pub available: bool,
    pub replay: Option<String>,
    pub running: bool,
    /// Newest last.
    pub results: Vec<BenchResult>,
    /// Index into `results` used as "Before" in the comparison.
    pub baseline: Option<usize>,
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
    pub patches: Vec<PatchRow>,
    pub bench: BenchModel,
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
            patches: vec![],
            bench: BenchModel::default(),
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

fn demo_tweak(
    id: &'static str,
    title: &'static str,
    summary: &'static str,
    category: Category,
    safety: Safety,
    icon: &'static str,
    needs_admin: bool,
    range: Option<(i64, i64, i64, i64)>,
    impact: &'static str,
    state: TweakState,
    undo: bool,
) -> TweakRow {
    TweakRow {
        info: TweakInfo { id, title, summary, category, safety, icon, needs_admin, range, impact },
        state,
        undo,
        preview: None,
        busy: false,
    }
}

impl Model {
    pub fn demo() -> Self {
        use Category::*;
        use Safety::*;
        use TweakState::*;
        let tweaks = vec![
            demo_tweak("gfx.render_scale", "Render scale", "Draw the 3D world at a lower resolution; the interface stays sharp.", Graphics, RenderOnly, "frame-corners", false, Some((50, 100, 5, 100)), "High", Value(75), true),
            demo_tweak("gfx.low_preset", "Low graphics values", "Sets textures, shadows and effects to their lowest values. Your current values are saved first.", Graphics, RenderOnly, "monitor", false, None, "High", Off, false),
            demo_tweak("gfx.shadows", "Shadows off", "Units and buildings stop casting shadows.", Graphics, RenderOnly, "image", false, None, "Medium", Off, false),
            demo_tweak("gfx.water", "Simple water", "Flat water without reflections or shore waves.", Graphics, RenderOnly, "waves", false, None, "Medium", On, true),
            demo_tweak("gfx.ambient", "Ambient animation off", "Stops waving grass, birds and drifting clouds.", Graphics, RenderOnly, "wind", false, None, "Low", Off, false),
            demo_tweak("sys.gpu_pref", "High-performance GPU", "Tells Windows to run the game on the dedicated graphics card.", System, SystemOnly, "monitor", false, None, "High", On, true),
            demo_tweak("sys.fso", "Fullscreen optimizations off", "Uses classic exclusive fullscreen, which lowers input delay on some PCs.", System, SystemOnly, "arrows-in", false, None, "Low", Off, false),
            demo_tweak("sys.priority", "High process priority", "Gives the game CPU time before background apps.", System, SystemOnly, "cpu", true, None, "Medium", Off, false),
            demo_tweak("sys.power_plan", "Performance power plan while playing", "Switches to the High performance plan when the game starts and back when it closes.", System, SystemOnly, "power", true, None, "Medium", Off, false),
            demo_tweak("sys.game_dvr", "Game DVR off", "Stops Windows recording gameplay in the background.", System, SystemOnly, "film-strip", false, None, "Low", On, true),
            demo_tweak("sys.timer", "Timer resolution 1 ms", "Steadier frame pacing on older Windows builds.", System, SystemOnly, "timer", false, None, "Low", Unavailable("Windows 11 manages this itself.".into()), false),
            demo_tweak("assets.intro", "Skip intro movies", "Goes straight to the menu when the game starts.", Assets, RenderOnly, "film-strip", false, None, "Low", On, true),
            demo_tweak("assets.particles", "Lighter particle effects", "Smaller fire, smoke and dust atlases. Fine-tune them under Effects.", Assets, RenderOnly, "sparkle", false, None, "High", Partial("3 of 5 atlases replaced. Apply again to finish.".into()), true),
            demo_tweak("assets.splash", "Plain loading screens", "Replaces large loading art with a plain screen.", Assets, RenderOnly, "image", false, None, "Low", Off, false),
            demo_tweak("assets.ambient_audio", "Smaller ambient audio bank", "Drops birdsong and ambience loops. Not yet verified for online games.", Assets, OfflineOnly, "speaker-high", false, None, "Low", Off, false),
        ];
        let preset = vec![
            ("gfx.render_scale", Some(75)),
            ("gfx.low_preset", None),
            ("gfx.shadows", None),
            ("gfx.water", None),
            ("sys.gpu_pref", None),
            ("sys.game_dvr", None),
            ("assets.intro", None),
            ("assets.particles", None),
        ];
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
        let p = |id: &str, title: &str, summary: &str, files, status: PatchStatus| PatchRow {
            id: id.into(),
            title: title.into(),
            summary: summary.into(),
            files,
            status,
            reason: (status == PatchStatus::UnsupportedBuild).then(|| "Made for game version 101.102.0.0; you have 101.103.57257.0.".into()),
        };
        use PatchStatus::*;
        let patches = vec![
            p("menu_bg", "Lighter menu background", "Static menu background instead of the animated scene. Less GPU use while in menus.", 2, NotApplied),
            p("loading_art", "Compressed loading screens", "Smaller loading-screen images; loads a little faster from slow disks.", 14, Applied),
            p("particle_pack", "Particle atlas pack", "Lighter fire and smoke atlases tuned for 8-player games.", 5, Outdated),
            p("audio_bank", "Reduced ambient audio bank", "Removes ambience loops from the audio bank.", 1, UnsupportedBuild),
        ];
        let bench = BenchModel {
            available: true,
            replay: Some("8p_arabia_castle_age.aoe2record".into()),
            running: false,
            results: vec![
                BenchResult { label: "Before tweaks".into(), when: "28 Nov, 21:14".into(), build: "101.103.57257.0".into(), avg_frame_ms: 14.8, low_1pct_fps: 41.0, cpu_pct: 63.0 },
                BenchResult { label: "Render scale 75".into(), when: "28 Nov, 21:31".into(), build: "101.103.57257.0".into(), avg_frame_ms: 12.6, low_1pct_fps: 49.0, cpu_pct: 58.0 },
                BenchResult { label: "Recommended preset".into(), when: "29 Nov, 18:02".into(), build: "101.103.57257.0".into(), avg_frame_ms: 11.2, low_1pct_fps: 58.0, cpu_pct: 51.0 },
            ],
            baseline: Some(0),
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
            h("assets.particles", "Lighter particle effects", "sparkle", "29 Nov, 18:00", &["File: particles\\fire_large.json (backed up)", "File: particles\\smoke_atlas.json (backed up)", "File: particles\\dust_atlas.json (backed up)"]),
            h("gfx.render_scale", "Render scale", "frame-corners", "28 Nov, 21:20", &["Registry: RenderScale was 100"]),
            h("gfx.water", "Simple water", "waves", "28 Nov, 21:20", &["Registry: WaterQuality was 2", "Registry: ShoreWaves was 1"]),
            h("sys.gpu_pref", "High-performance GPU", "monitor", "28 Nov, 21:12", &["Registry: GpuPreference did not exist"]),
            h("sys.game_dvr", "Game DVR off", "film-strip", "28 Nov, 21:12", &["Registry: AppCaptureEnabled was 1", "Registry: GameDVR_Enabled was 1"]),
            h("assets.intro", "Skip intro movies", "film-strip", "28 Nov, 21:10", &["File: movies\\intro.wmv (backed up)", "File: movies\\logos.wmv (backed up)"]),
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
            },
            tweaks,
            preset,
            effects,
            launch,
            mods,
            hotkeys,
            options,
            patches,
            bench,
            history,
            settings: SettingsModel {
                manual_dir: None,
                data_dir: "%APPDATA%\\SenseiDE".into(),
                candidates: vec![("Steam".into(), "C:\\Program Files (x86)\\Steam\\steamapps\\common\\AoE2DE".into())],
            },
        }
    }
}
