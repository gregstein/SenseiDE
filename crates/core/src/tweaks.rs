//! All concrete tweaks. The UI lists them in this order within each category.
//!
//! Every `apply` journals what it is about to overwrite before touching it, and every `revert`
//! puts back exactly what was journaled (for shared values such as the AppCompat Layers string,
//! only this tweak's own part is undone, so two tweaks on one value can be undone in any order).

use crate::journal::{RegData, Saved};
use crate::reg::{self, Hive};
use crate::settings::Settings;
use crate::{util, watcher, Category, GameInstall, Journal, Safety, Tweak, TweakId, TweakInfo, TweakState};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The game's own settings key (graphics, audio...).
pub const GAME_KEY: &str = r"Software\Microsoft\Microsoft Games\Age of Empires II DE";
pub const GPU_PREF_KEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
pub const LAYERS_KEY: &str = r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";
pub const IFEO_PERF_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\AoE2DE_s.exe\PerfOptions";
pub const SPLASH_REL: &str = r"resources\_launcher\loading_slash_sml.bmp";

/// The small splash image (from SenseiDE 2).
pub static LIGHT_SPLASH_BMP: &[u8] = include_bytes!("../../../legacy/DE Sensei/Resources/loading_slash_sml.bmp");

pub mod ids {
    pub const RENDER_SCALE: &str = "render_scale";
    pub const FPS_CAP: &str = "fps_cap";
    pub const VSYNC_OFF: &str = "vsync_off";
    pub const PARTICLES_OFF: &str = "particles_off";
    pub const WATER_3D_OFF: &str = "water_3d_off";
    pub const BEACH_WAVES_OFF: &str = "beach_waves_off";
    pub const POSTFX_OFF: &str = "postfx_off";
    pub const BLOOD_OFF: &str = "blood_off";
    pub const ANTIALIAS_OFF: &str = "antialias_off";
    pub const STANDARD_SPRITES: &str = "standard_sprites";
    pub const MUTE_UNFOCUSED: &str = "mute_unfocused";
    pub const GPU_HIGH_PERF: &str = "gpu_high_perf";
    pub const FSO_OFF: &str = "fso_off";
    pub const DPI_OVERRIDE: &str = "dpi_override";
    pub const HIGH_PRIORITY_IFEO: &str = "high_priority_ifeo";
    pub const GAME_DVR_OFF: &str = "game_dvr_off";
    pub const GAME_MODE_ON: &str = "game_mode_on";
    pub const POWER_SESSION: &str = "power_session";
    pub const LIGHT_SPLASH: &str = "light_splash";
    pub const GLOW_OFF: &str = "glow_off";
    pub const FULLSCREEN: &str = "fullscreen";
    pub const BATTLE_EFFECTS_OFF: &str = "battle_effects_off";
    pub const STEAM_OVERLAY_OFF: &str = "steam_overlay_off";
    pub const GAMEBAR_OFF: &str = "gamebar_off";
    pub const WINDOWED_OPT: &str = "windowed_opt";
    pub const HAGS_ON: &str = "hags_on";
    pub const MMCSS_GAMES: &str = "mmcss_games";
    pub const NET_THROTTLE_OFF: &str = "net_throttle_off";
    pub const CALM_BACKGROUND: &str = "calm_background";
    pub const FREE_RAM: &str = "free_ram";
    pub const FASTER_START: &str = "faster_start";
    pub const QUIET_NOTIFICATIONS: &str = "quiet_notifications";
    pub const FOG_BORDER_OFF: &str = "fog_border_off";
    pub const UI_AA_OFF: &str = "ui_aa_off";
    pub const SHORT_TREES: &str = "short_trees";
    pub const MENU_NEWS_OFF: &str = "menu_news_off";
}

pub const MMCSS_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile";
pub const MMCSS_GAMES_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games";

#[allow(clippy::too_many_arguments)]
fn info(id: TweakId, title: &'static str, summary: &'static str, category: Category, safety: Safety, icon: &'static str, impact: &'static str, needs_admin: bool, range: Option<(i64, i64, i64, i64)>) -> TweakInfo {
    TweakInfo { id, title, summary, category, safety, icon, needs_admin, range, impact }
}

/// A game graphics setting: (value name, value when on, value to turn off). The "off" value is
/// the game's own default, or the other choice where the default is already the "on" value.
fn gfx(id: TweakId, title: &'static str, summary: &'static str, icon: &'static str, impact: &'static str, values: &[(&str, u32, u32)]) -> Box<dyn Tweak> {
    Box::new(RegToggle {
        info: info(id, title, summary, Category::Graphics, Safety::RenderOnly, icon, impact, false, None),
        values: values.iter().map(|(n, on, off)| RegVal::new(Hive::CurrentUser, GAME_KEY, n, RegData::Dword(*on)).off(RegData::Dword(*off))).collect(),
    })
}

pub fn all() -> Vec<Box<dyn Tweak>> {
    use ids::*;
    vec![
        // ---- Graphics (the game's registry settings) ----
        Box::new(RegNumber {
            info: info(RENDER_SCALE, "Render scale", "Set 75% on a laptop or an older graphics card, and 50% if the game still stutters. Keep 100% on a fast PC. The battlefield is drawn smaller and scaled up while menus and text stay sharp: the biggest FPS gain on weak graphics cards.", Category::Graphics, Safety::RenderOnly, "frame-corners", "High", false, Some((30, 100, 5, 75))),
            hive: Hive::CurrentUser, key: GAME_KEY.into(), name: "Game Render Scale".into(),
        }),
        Box::new(RegNumber {
            info: info(FPS_CAP, "Frame rate cap", "Set 60 fps on a low-end PC. A lower cap leaves more processor time for the game itself, so big late-game battles stay smooth (in our test 120 fps used 60% less CPU than no cap). Go to 120 or more only with a fast PC and a high-refresh monitor. 301 means no cap.", Category::Graphics, Safety::RenderOnly, "gauge", "High", false, Some((30, 301, 1, 60))),
            hive: Hive::CurrentUser, key: GAME_KEY.into(), name: "FrameLimit".into(),
        }),
        gfx(VSYNC_OFF, "VSync off", "Turn on for lower input lag. Keep the frame rate cap at 60 or 120 with it, otherwise the game draws as many frames as it can and burns CPU.", "monitor", "Medium", &[("Render Vsync", 0, 1)]),
        gfx(PARTICLES_OFF, "Particles off", "Turn on if big fights stutter. Hides smoke, dust, sparks and other particles; units and buildings look the same.", "sparkle", "High", &[("Particles", 0, 1)]),
        gfx(WATER_3D_OFF, "3D water off", "Turn on if water maps (Islands, Team Islands) run slower than land maps. Water is drawn flat instead of animated in 3D.", "drop", "Medium", &[("Render 3D Water", 0, 1)]),
        gfx(BEACH_WAVES_OFF, "Beach waves off", "Turn on for a small gain on coastal maps. Removes the animated waves along shorelines.", "waves", "Low", &[("Beach Waves", 0, 1)]),
        gfx(POSTFX_OFF, "Post-processing off", "Turn on unless you love the look. Removes bloom, fog, vignette, sharpening, color correction and edge blur: fewer full-screen passes every frame and a clearer picture.", "image", "Medium",
            &[("Bloom", 0, 1), ("Fog", 0, 1), ("Vignette", 0, 1), ("Unsharp", 0, 0), ("Color Correction", 0, 1), ("EdgeBlur", 0, 1), ("Distance Fog", 0, 0)]),
        gfx(STANDARD_SPRITES, "Standard-resolution sprites", "Turn on if your PC has 8 GB of RAM or less, or a graphics card with 4 GB or less. Uses the normal sprites instead of the 2x (UHD) set: far less memory and faster loading. On a 1080p screen you will not see a difference.", "stack", "High", &[("Graphics 2x", 0, 1)]),
        gfx(ANTIALIAS_OFF, "Anti-aliasing off", "Turn on with integrated graphics (Intel or AMD laptop chips). Skips edge smoothing, one of the costlier full-screen passes.", "frame-corners", "Medium", &[("AntiAlias", 0, 1)]),
        gfx(BLOOD_OFF, "Blood off", "Turn on for a tiny gain, or if you prefer no blood. Units die without blood effects.", "eye-slash", "Low", &[("Blood", 0, 1)]),
        gfx(MUTE_UNFOCUSED, "Mute when unfocused", "Turn on if you Alt-Tab during games. The game goes quiet while another window is in front.", "speaker", "Low", &[("Mute on Focus Lost", 1, 0)]),
        gfx(FULLSCREEN, "Exclusive fullscreen", "Turn on unless you Alt-Tab a lot or keep a window over the game. Fullscreen skips desktop composition, so frames arrive at a steadier pace than in a window.", "monitor", "Medium", &[("Mode Display", 1, 0)]),
        gfx(MENU_NEWS_OFF, "Main-menu news off", "Turn on for a lighter main menu. The game's own \"Show Flight News\" option: the news panel and its pictures no longer slide in when you reach the menu. Nothing changes in matches.", "eye-slash", "Low", &[("Flight News", 0, 1)]),
        gfx(FOG_BORDER_OFF, "Fog-of-war border off", "Turn on for a small gain. Removes the shaded edge drawn where explored land meets the fog of war; what you can see stays the same.", "eye-slash", "Low", &[("Fog Border", 0, 1)]),
        gfx(UI_AA_OFF, "Interface smoothing off", "Turn on with integrated graphics (Intel or AMD laptop chips). Skips edge smoothing on the interface and text, a full-screen pass the game draws on top of the battlefield; text looks slightly crisper.", "frame-corners", "Low", &[("AntiAlias UI", 0, 1), ("AntiAlias Text", 0, 1)]),
        Box::new(AopToggle {
            info: info(SHORT_TREES, "Short trees", "Turn on if forest-heavy maps (Black Forest, Arena) run slower than open maps. Trees are drawn shorter, so fewer sprites overlap and you can see units behind the woods. The game's own option, allowed in every lobby.", Category::Graphics, Safety::RenderOnly, "image", "Medium", false, None),
            key: "SmallTrees", on: 1, off: 0,
        }),
        Box::new(AopToggle {
            info: info(GLOW_OFF, "Highlight glow off", "Turn on for a small gain. Removes the glow around highlighted and selected objects; selection circles stay.", Category::Graphics, Safety::RenderOnly, "sparkle", "Low", false, None),
            key: "Glow Highlights", on: 0, off: 1,
        }),
        // ---- System (Windows) ----
        Box::new(ExeString {
            info: info(GPU_HIGH_PERF, "Use the fast GPU", "Turn on if your PC has two graphics chips (most gaming laptops). Windows then runs AoE2 on the fast graphics card instead of the power-saving one.", Category::System, Safety::SystemOnly, "lightning", "High", false, None),
            key: GPU_PREF_KEY.into(), kind: ExeStringKind::GpuPreference,
        }),
        Box::new(ExeString {
            info: info(FSO_OFF, "Fullscreen optimizations off", "Leave off if you record or stream (OBS), use overlays (Discord, Steam, picture-in-picture video) or Alt-Tab: in true fullscreen the menus flicker and flash black when another window is on top. Turn on only if fullscreen stutters and you use none of these.", Category::System, Safety::SystemOnly, "arrows-in", "Low", false, None),
            key: LAYERS_KEY.into(), kind: ExeStringKind::Layer { flag: "DISABLEDXMAXIMIZEDWINDOWEDMODE", conflicts: &[] },
        }),
        Box::new(ExeString {
            info: info(DPI_OVERRIDE, "High-DPI scaling override", "Turn on if the game looks blurry or the wrong size with Windows display scaling above 100%. The game then handles scaling itself.", Category::System, Safety::SystemOnly, "cursor", "Low", false, None),
            key: LAYERS_KEY.into(), kind: ExeStringKind::Layer { flag: "HIGHDPIAWARE", conflicts: &["DPIUNAWARE", "GDIDPISCALING"] },
        }),
        Box::new(RegToggle {
            info: info(HIGH_PRIORITY_IFEO, "High CPU priority at launch", "Turn on if other programs run while you play. Windows starts AoE2 with High priority every time, so the game gets the processor first. Needs administrator.", Category::System, Safety::SystemOnly, "rocket", "Low", true, None),
            values: vec![RegVal::new(Hive::LocalMachine, IFEO_PERF_KEY, "CpuPriorityClass", RegData::Dword(3))],
        }),
        Box::new(RegToggle {
            info: info(GAME_DVR_OFF, "Game DVR off", "Turn on unless you record clips with Xbox Game Bar. Stops its background recording, which costs FPS even when you never save a clip.", Category::System, Safety::SystemOnly, "film", "Medium", false, None),
            values: vec![
                RegVal::new(Hive::CurrentUser, r"System\GameConfigStore", "GameDVR_Enabled", RegData::Dword(0)).off(RegData::Dword(1)),
                RegVal::new(Hive::CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled", RegData::Dword(0)).off(RegData::Dword(1)),
            ],
        }),
        Box::new(RegToggle {
            info: info(GAME_MODE_ON, "Windows Game Mode on", "Turn on. Windows puts the game first and holds back updates and background work while you play.", Category::System, Safety::SystemOnly, "game-controller", "Low", false, None),
            values: vec![RegVal::new(Hive::CurrentUser, r"Software\Microsoft\GameBar", "AutoGameModeEnabled", RegData::Dword(1)).off(RegData::Dword(0))],
        }),
        Box::new(SteamOverlay {
            info: info(STEAM_OVERLAY_OFF, "Steam overlay off for AoE2", "Turn on unless you use Steam chat or the Steam browser in-game. Stops Steam drawing its overlay over AoE2, which costs frame time and can cause stutter.", Category::System, Safety::SystemOnly, "stack", "Low", false, None),
        }),
        Box::new(RegToggle {
            info: info(GAMEBAR_OFF, "Xbox Game Bar overlay off", "Turn on unless you use Win+G. Stops the Game Bar overlay opening over the game by accident.", Category::System, Safety::SystemOnly, "game-controller", "Low", false, None),
            values: vec![
                RegVal::new(Hive::CurrentUser, r"Software\Microsoft\GameBar", "UseNexusForGameBarEnabled", RegData::Dword(0)).off(RegData::Dword(1)),
                RegVal::new(Hive::CurrentUser, r"Software\Microsoft\GameBar", "ShowStartupPanel", RegData::Dword(0)).off(RegData::Dword(1)),
            ],
        }),
        Box::new(GlobalKv {
            info: info(WINDOWED_OPT, "Optimizations for windowed games", "Turn on (Windows 11). Windowed and borderless games are shown the efficient way: lower latency and fewer dropped frames.", Category::System, Safety::SystemOnly, "frame-corners", "Low", false, None),
            key: GPU_PREF_KEY.into(), name: "DirectXUserGlobalSettings".into(), item: "SwapEffectUpgradeEnable", value: "1", min_windows_build: Some(22000),
        }),
        Box::new(RegToggle {
            info: info(HAGS_ON, "Hardware-accelerated GPU scheduling", "Turn on with a recent graphics card (NVIDIA GTX 1000, AMD RX 5000 or newer), then restart Windows. The card manages its own work queue, which can lower latency. Needs administrator.", Category::System, Safety::SystemOnly, "cpu", "Low", true, None),
            values: vec![RegVal::new(Hive::LocalMachine, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode", RegData::Dword(2))],
        }),
        Box::new(RegToggle {
            info: info(MMCSS_GAMES, "Favour games in the multimedia scheduler", "Turn on to give games more processor and graphics time in Windows' multimedia scheduler, with less held back for background tasks. Needs administrator.", Category::System, Safety::SystemOnly, "timer", "Low", true, None),
            values: vec![
                RegVal::new(Hive::LocalMachine, MMCSS_GAMES_KEY, "GPU Priority", RegData::Dword(8)),
                RegVal::new(Hive::LocalMachine, MMCSS_GAMES_KEY, "Priority", RegData::Dword(6)),
                RegVal::new(Hive::LocalMachine, MMCSS_GAMES_KEY, "Scheduling Category", RegData::Sz("High".into())),
                RegVal::new(Hive::LocalMachine, MMCSS_GAMES_KEY, "SFIO Priority", RegData::Sz("High".into())),
                RegVal::new(Hive::LocalMachine, MMCSS_KEY, "SystemResponsiveness", RegData::Dword(10)),
            ],
        }),
        Box::new(RegToggle {
            info: info(NET_THROTTLE_OFF, "Network throttling off", "Turn on if music or a video plays while you are in an online game. Windows stops limiting network traffic while media plays. Needs administrator.", Category::System, Safety::SystemOnly, "wind", "Low", true, None),
            values: vec![RegVal::new(Hive::LocalMachine, MMCSS_KEY, "NetworkThrottlingIndex", RegData::Dword(0xFFFF_FFFF))],
        }),
        Box::new(PowerSession {
            info: info(POWER_SESSION, "High-performance mode while playing", "Turn on, especially on laptops. While AoE2 runs, SenseiDE switches to the High performance power plan and raises the game's priority, then switches back when it closes.", Category::System, Safety::SystemOnly, "power", "Medium", false, None),
            root: None,
        }),
        Box::new(WatchFlag {
            info: info(CALM_BACKGROUND, "Calm background apps while playing", "Turn on if a browser, Discord or a launcher stays open while you play. They drop to Below normal priority while AoE2 runs and go back when it closes.", Category::System, Safety::SystemOnly, "shield-check", "Medium", false, None),
            flag: "calm_background_while_playing", root: None,
        }),
        Box::new(WatchFlag {
            info: info(FREE_RAM, "Free RAM when the game starts", "Turn on if your PC has 8 GB of RAM or less. When AoE2 starts, other programs hand back memory they are not using.", Category::System, Safety::SystemOnly, "broom", "Low", false, None),
            flag: "free_ram_on_start", root: None,
        }),
        Box::new(WatchFlag {
            info: info(QUIET_NOTIFICATIONS, "Mute notifications while playing", "Turn on to stop pop-ups over the game. Windows notifications are off while AoE2 runs and come back when it closes.", Category::System, Safety::SystemOnly, "speaker", "Low", false, None),
            flag: "quiet_notifications_while_playing", root: None,
        }),
        Box::new(WatchFlag {
            info: info(FASTER_START, "Faster game start", "Turn on if the game is on a hard drive (HDD). When SenseiDE opens, it reads the files the game loads before its main menu in the background (about a minute and a half), so Windows keeps them in memory. Start the game after that and it gets ready about twice as fast: 25 s instead of 55 s in our test. Uses about 4.5 GB of free memory, which Windows hands back to other programs when they need it.", Category::System, Safety::SystemOnly, "rocket", "Medium", false, None),
            flag: "preload_game_files", root: None,
        }),
        // ---- Assets (files in the install) ----
        Box::new(FileReplace {
            info: info(LIGHT_SPLASH, "Lighter loading splash", "Turn on for a slightly quicker start. Swaps the 900 KB loading picture for a small one; the original is backed up.", Category::Assets, Safety::RenderOnly, "stack", "Low", false, None),
            rel: SPLASH_REL.into(), bytes: LIGHT_SPLASH_BMP,
        }),
        Box::new(BattleEffects {
            info: info(BATTLE_EFFECTS_OFF, "Heavy battle effects off", "Turn on if large battles drop frames. Turns off the costliest fight effects: fire, smoke, impacts, explosions, muzzle flashes, splashes and ship wakes. Originals are backed up.", Category::Assets, Safety::RenderOnly, "flame", "Medium", false, None),
        }),
    ]
}

pub fn by_id(id: &str) -> Option<Box<dyn Tweak>> {
    all().into_iter().find(|t| t.info().id == id)
}

/// Tweaks "Apply all" leaves out: they help only in one situation and cause trouble in others,
/// so the player turns them on one by one. Fullscreen optimizations off makes the game's menus
/// flicker and flash black whenever a window (OBS, an overlay, picture-in-picture video) sits on top.
pub const NOT_IN_APPLY_ALL: [TweakId; 1] = [ids::FSO_OFF];

/// Apply a set of tweaks recommended for low-end PCs in 8-player games (all RenderOnly/SystemOnly).
pub fn low_end_preset() -> Vec<(&'static str, Option<i64>)> {
    use ids::*;
    vec![
        (RENDER_SCALE, Some(75)),
        (FPS_CAP, Some(60)),
        (PARTICLES_OFF, None),
        (WATER_3D_OFF, None),
        (BEACH_WAVES_OFF, None),
        (POSTFX_OFF, None),
        (ANTIALIAS_OFF, None),
        (STANDARD_SPRITES, None),
        (GPU_HIGH_PERF, None),
        (GAME_DVR_OFF, None),
        (GAME_MODE_ON, None),
        (POWER_SESSION, None),
        (FULLSCREEN, None),
        (BATTLE_EFFECTS_OFF, None),
        (GAMEBAR_OFF, None),
        (WINDOWED_OPT, None),
        (CALM_BACKGROUND, None),
        (FREE_RAM, None),
        (SHORT_TREES, None),
    ]
}

/// "Undo everything": every known tweak's own revert (newest first), particle atlases with
/// their stale-backup rules, then a plain journal restore for anything else (including entries
/// left by older SenseiDE versions).
pub fn revert_all(game: &GameInstall, journal: &mut Journal) -> Result<()> {
    let tweaks = all();
    let mut errors = Vec::new();
    for id in journal.active().into_iter().rev() {
        let r = if let Some(t) = tweaks.iter().find(|t| t.info().id == id) {
            t.revert(game, journal)
        } else if let Some(file) = id.strip_prefix(crate::effects::TWEAK_PREFIX) {
            crate::effects::restore(game, journal, &[file.to_string()])
        } else {
            journal.restore(&id)
        };
        if let Err(e) = r {
            errors.push(format!("{id}: {e:#}"));
        }
    }
    if errors.is_empty() { Ok(()) } else { bail!(errors.join("\n")) }
}

/// Journal hook for notes that need undoing (see [`Journal::restore`]).
pub(crate) fn restore_note(root: &Path, guard: bool, _tweak: &str, key: &str, value: &str) -> Result<()> {
    if let Some(rest) = key.strip_prefix("created_key:") {
        let (hive, k) = rest.split_once(':').context("bad created_key note")?;
        reg::delete_key_if_empty(Hive::parse(hive)?, k)?;
        return Ok(());
    }
    match key {
        crate::launch::LAUNCH_OPTIONS_NOTE => crate::launch::restore_launch_options_note(value, guard),
        crate::profile::AOP_NOTE => crate::profile::restore_option_note(value),
        crate::launch::APP_VALUE_NOTE => crate::launch::restore_app_value_note(value, guard),
        WATCH_FLAG_NOTE => {
            let n: WatchFlagNote = serde_json::from_str(value)?;
            let mut s = Settings::load(Some(root))?;
            if let Some(f) = s.watch_flag_mut(&n.flag) {
                *f = n.prev;
            }
            s.save()
        }
        POWER_NOTE => {
            let n: PowerNote = serde_json::from_str(value)?;
            let mut s = Settings::load(Some(root))?;
            s.power_plan_while_playing = n.prev_power;
            s.high_priority_while_playing = n.prev_priority;
            s.perf_scheme = n.prev_perf;
            s.save()
        }
        POWER_CREATED_NOTE => {
            let n: CreatedScheme = serde_json::from_str(value)?;
            if watcher::active_scheme().ok().is_some_and(|a| a.eq_ignore_ascii_case(&n.guid)) {
                watcher::set_active_scheme(&n.fallback)?;
            }
            if watcher::scheme_exists(&n.guid) {
                watcher::delete_scheme(&n.guid)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Close-the-game guard for the game's own settings key: AoE2 rewrites it when it exits,
/// so a change made while it runs would be lost.
fn guard_reg(hive: Hive, key: &str) -> Result<()> {
    if hive == Hive::CurrentUser && key.eq_ignore_ascii_case(GAME_KEY) && GameInstall::is_running() {
        bail!("Close the game first: it rewrites its graphics settings when it exits.");
    }
    Ok(())
}

/// Journal the keys we are about to create so a revert can remove them again (if empty).
fn note_created_keys(journal: &mut Journal, id: &str, build: &str, hive: Hive, key: &str) -> Result<()> {
    for k in reg::missing_keys(hive, key)? {
        journal.remember_note(id, build, &format!("created_key:{}:{}", hive.as_str(), k), "")?;
    }
    Ok(())
}

// ---- registry toggles ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct RegVal {
    pub hive: Hive,
    pub key: String,
    pub name: String,
    pub on: RegData,
    /// The default to write when turning off a value set outside SenseiDE (`None`: unknown).
    pub off: Option<RegData>,
}

impl RegVal {
    pub fn new(hive: Hive, key: &str, name: &str, on: RegData) -> RegVal {
        RegVal { hive, key: key.into(), name: name.into(), on, off: None }
    }
    pub fn off(mut self, data: RegData) -> RegVal {
        self.off = Some(data);
        self
    }
}

/// On = every value equals its `on` data.
pub struct RegToggle {
    pub info: TweakInfo,
    pub values: Vec<RegVal>,
}

impl Tweak for RegToggle {
    fn info(&self) -> TweakInfo { self.info.clone() }

    fn state(&self, _game: &GameInstall) -> TweakState {
        for v in &self.values {
            match reg::read(v.hive, &v.key, &v.name) {
                Ok(Some(d)) if d == v.on => {}
                Ok(_) => return TweakState::Off,
                Err(e) => return TweakState::Unavailable(format!("{e:#}")),
            }
        }
        TweakState::On
    }

    fn apply(&self, game: &GameInstall, journal: &mut Journal, _value: Option<i64>) -> Result<()> {
        let id = self.info.id;
        for v in &self.values {
            guard_reg(v.hive, &v.key)?;
        }
        for v in &self.values {
            note_created_keys(journal, id, &game.build, v.hive, &v.key)?;
            journal.remember_reg(id, &game.build, v.hive.as_str(), &v.key, &v.name)?;
        }
        for v in &self.values {
            reg::write(v.hive, &v.key, &v.name, &v.on)?;
        }
        Ok(())
    }

    fn revert(&self, _game: &GameInstall, journal: &mut Journal) -> Result<()> {
        for v in &self.values {
            guard_reg(v.hive, &v.key)?;
        }
        journal.restore(self.info.id)
    }

    fn can_reset(&self) -> bool {
        !self.info.needs_admin && self.values.iter().all(|v| v.off.is_some())
    }

    fn reset(&self, _game: &GameInstall, _journal: &Journal) -> Result<()> {
        if !self.can_reset() {
            bail!("SenseiDE does not know this setting's default, so it cannot turn it off.");
        }
        for v in &self.values {
            guard_reg(v.hive, &v.key)?;
        }
        for v in &self.values {
            if let Some(off) = &v.off {
                reg::write(v.hive, &v.key, &v.name, off)?;
            }
        }
        Ok(())
    }
}

/// A DWORD with a range (render scale, FPS cap). State is the current value.
pub struct RegNumber {
    pub info: TweakInfo,
    pub hive: Hive,
    pub key: String,
    pub name: String,
}

impl Tweak for RegNumber {
    fn info(&self) -> TweakInfo { self.info.clone() }

    fn state(&self, _game: &GameInstall) -> TweakState {
        match reg::read_dword(self.hive, &self.key, &self.name) {
            Ok(Some(v)) => TweakState::Value(v as i64),
            Ok(None) => TweakState::Off,
            Err(e) => TweakState::Unavailable(format!("{e:#}")),
        }
    }

    fn apply(&self, game: &GameInstall, journal: &mut Journal, value: Option<i64>) -> Result<()> {
        let (min, max, _, default) = self.info.range.unwrap_or((0, u32::MAX as i64, 1, 0));
        let v = value.unwrap_or(default).clamp(min, max);
        guard_reg(self.hive, &self.key)?;
        note_created_keys(journal, self.info.id, &game.build, self.hive, &self.key)?;
        journal.remember_reg(self.info.id, &game.build, self.hive.as_str(), &self.key, &self.name)?;
        reg::write(self.hive, &self.key, &self.name, &RegData::Dword(v as u32))
    }

    fn revert(&self, _game: &GameInstall, journal: &mut Journal) -> Result<()> {
        guard_reg(self.hive, &self.key)?;
        journal.restore(self.info.id)
    }
}

// ---- per-exe string values (AppCompat Layers, GPU preference) -----------------------------------

/// Split a Layers string ("~ FLAG FLAG") into (has "~", flags).
pub fn layers_parse(s: &str) -> (bool, Vec<String>) {
    let mut tilde = false;
    let mut flags = Vec::new();
    for (i, t) in s.split_whitespace().enumerate() {
        if i == 0 && t == "~" {
            tilde = true;
        } else if let Some(rest) = t.strip_prefix('~').filter(|_| i == 0) {
            tilde = true;
            if !rest.is_empty() {
                flags.push(rest.to_string());
            }
        } else {
            flags.push(t.to_string());
        }
    }
    (tilde, flags)
}

/// Add/remove flags (case-insensitive), keeping every other flag and its order.
/// `None` in or out means "no value". New values get the "~ " prefix Windows uses in HKCU.
pub fn layers_edit(current: Option<&str>, add: &[&str], remove: &[&str]) -> Option<String> {
    let (tilde, mut flags) = match current {
        Some(s) => layers_parse(s),
        None => (true, Vec::new()),
    };
    let tilde = tilde || current.map(str::trim).unwrap_or("").is_empty();
    flags.retain(|f| !remove.iter().any(|r| r.eq_ignore_ascii_case(f)));
    for a in add {
        if !flags.iter().any(|f| f.eq_ignore_ascii_case(a)) {
            flags.push(a.to_string());
        }
    }
    if flags.is_empty() {
        return None;
    }
    Some(if tilde { format!("~ {}", flags.join(" ")) } else { flags.join(" ") })
}

pub fn layers_has(s: Option<&str>, flag: &str) -> bool {
    s.is_some_and(|s| layers_parse(s).1.iter().any(|f| f.eq_ignore_ascii_case(flag)))
}

/// "GpuPreference=2;SwapEffectUpgradeEnable=1;" -> pairs.
pub fn gpu_pref_parse(s: &str) -> Vec<(String, String)> {
    s.split(';')
        .filter(|p| !p.trim().is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (k.trim().to_string(), v.trim().to_string()),
            None => (p.trim().to_string(), String::new()),
        })
        .collect()
}

pub fn gpu_pref_get(s: Option<&str>, key: &str) -> Option<String> {
    gpu_pref_parse(s?).into_iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
}

/// Set (Some) or remove (None) one key, keeping the others. `None` result = delete the value.
pub fn gpu_pref_set(current: Option<&str>, key: &str, value: Option<&str>) -> Option<String> {
    let mut pairs = current.map(gpu_pref_parse).unwrap_or_default();
    match value {
        Some(v) => match pairs.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
            Some(p) => p.1 = v.to_string(),
            None => pairs.push((key.to_string(), v.to_string())),
        },
        None => pairs.retain(|(k, _)| !k.eq_ignore_ascii_case(key)),
    }
    if pairs.is_empty() {
        return None;
    }
    Some(pairs.iter().map(|(k, v)| format!("{k}={v};")).collect())
}

#[derive(Clone, Debug)]
pub enum ExeStringKind {
    /// A flag in HKCU AppCompatFlags\Layers; `conflicts` are removed while it is on.
    Layer { flag: &'static str, conflicts: &'static [&'static str] },
    /// GpuPreference=2 in DirectX UserGpuPreferences.
    GpuPreference,
}

/// A REG_SZ named after the game's exe path, edited in place (other content preserved).
pub struct ExeString {
    pub info: TweakInfo,
    pub key: String,
    pub kind: ExeStringKind,
}

impl ExeString {
    fn name(game: &GameInstall) -> String {
        game.exe().to_string_lossy().into_owned()
    }
    fn read(&self, game: &GameInstall) -> Result<Option<String>> {
        reg::read_string(Hive::CurrentUser, &self.key, &Self::name(game))
    }
    fn write(&self, game: &GameInstall, v: Option<String>) -> Result<()> {
        match v {
            Some(s) => reg::write(Hive::CurrentUser, &self.key, &Self::name(game), &RegData::Sz(s)),
            None => reg::delete_value(Hive::CurrentUser, &self.key, &Self::name(game)),
        }
    }
    pub fn is_on(&self, s: Option<&str>) -> bool {
        match &self.kind {
            ExeStringKind::Layer { flag, .. } => layers_has(s, flag),
            ExeStringKind::GpuPreference => gpu_pref_get(s, "GpuPreference").as_deref() == Some("2"),
        }
    }
    pub fn turned_on(&self, s: Option<&str>) -> Option<String> {
        match &self.kind {
            ExeStringKind::Layer { flag, conflicts } => layers_edit(s, &[flag], conflicts),
            ExeStringKind::GpuPreference => gpu_pref_set(s, "GpuPreference", Some("2")),
        }
    }
    /// Undo only this tweak's part: `original` is what was there before the first apply.
    pub fn turned_back(&self, original: Option<&str>, current: Option<&str>) -> Option<String> {
        match &self.kind {
            ExeStringKind::Layer { flag, conflicts } => {
                let remove: Vec<&str> = if layers_has(original, flag) { vec![] } else { vec![flag] };
                let add: Vec<&str> = conflicts.iter().copied().filter(|c| layers_has(original, c)).collect();
                layers_edit(current, &add, &remove)
            }
            ExeStringKind::GpuPreference => {
                let orig = gpu_pref_get(original, "GpuPreference");
                gpu_pref_set(current, "GpuPreference", orig.as_deref())
            }
        }
    }
}

impl Tweak for ExeString {
    fn info(&self) -> TweakInfo { self.info.clone() }

    fn state(&self, game: &GameInstall) -> TweakState {
        match self.read(game) {
            Ok(v) if self.is_on(v.as_deref()) => TweakState::On,
            Ok(_) => TweakState::Off,
            Err(e) => TweakState::Unavailable(format!("{e:#}")),
        }
    }

    fn apply(&self, game: &GameInstall, journal: &mut Journal, _value: Option<i64>) -> Result<()> {
        journal.remember_reg(self.info.id, &game.build, "HKCU", &self.key, &Self::name(game))?;
        let cur = self.read(game)?;
        self.write(game, self.turned_on(cur.as_deref()))
    }

    fn revert(&self, game: &GameInstall, journal: &mut Journal) -> Result<()> {
        let id = self.info.id;
        let Some(entry) = journal.entry(id) else { return Ok(()) };
        let original = entry.saved.iter().find_map(|s| match s {
            Saved::Reg { original, .. } => Some(original.clone()),
            _ => None,
        });
        let Some(original) = original else { return journal.forget(id) };
        let orig = match original {
            Some(RegData::Sz(s)) | Some(RegData::ExpandSz(s)) => Some(s),
            _ => None,
        };
        let cur = self.read(game)?;
        self.write(game, self.turned_back(orig.as_deref(), cur.as_deref()))?;
        journal.forget(id)
    }

    fn can_reset(&self) -> bool {
        true
    }

    /// Takes out only this tweak's flag (or GPU preference); the rest of the string stays.
    fn reset(&self, game: &GameInstall, _journal: &Journal) -> Result<()> {
        let cur = self.read(game)?;
        self.write(game, self.turned_back(None, cur.as_deref()))
    }
}

// ---- power plan while playing -------------------------------------------------------------------

const POWER_NOTE: &str = "power_session";
const POWER_CREATED_NOTE: &str = "power_scheme_created";

#[derive(Serialize, Deserialize)]
struct PowerNote {
    /// Active scheme when the tweak was turned on.
    original: String,
    prev_power: bool,
    prev_priority: bool,
    prev_perf: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct CreatedScheme {
    guid: String,
    fallback: String,
}

/// Turns on the watcher's power plan + priority switching (the watcher does the switching).
pub struct PowerSession {
    pub info: TweakInfo,
    /// Settings folder; `None` = %APPDATA%\SenseiDE.
    pub root: Option<PathBuf>,
}

impl Tweak for PowerSession {
    fn info(&self) -> TweakInfo { self.info.clone() }

    fn state(&self, _game: &GameInstall) -> TweakState {
        match Settings::load(self.root.as_deref()) {
            Ok(s) if s.power_plan_while_playing => TweakState::On,
            Ok(_) => TweakState::Off,
            Err(e) => TweakState::Unavailable(format!("{e:#}")),
        }
    }

    /// After this, pass the new settings to a running watcher (`WatcherHandle::update`).
    fn apply(&self, game: &GameInstall, journal: &mut Journal, _value: Option<i64>) -> Result<()> {
        let id = self.info.id;
        let mut s = Settings::load(Some(&journal.root))?;
        let original = watcher::active_scheme()?;
        let note = PowerNote { original: original.clone(), prev_power: s.power_plan_while_playing, prev_priority: s.high_priority_while_playing, prev_perf: s.perf_scheme.clone() };
        journal.remember_note(id, &game.build, POWER_NOTE, &serde_json::to_string(&note)?)?;
        let (perf, created) = watcher::ensure_perf_scheme(s.perf_scheme.as_deref())?;
        if created {
            let c = CreatedScheme { guid: perf.clone(), fallback: original };
            journal.remember_note(id, &game.build, POWER_CREATED_NOTE, &serde_json::to_string(&c)?)?;
        }
        s.power_plan_while_playing = true;
        s.high_priority_while_playing = true;
        s.perf_scheme = Some(perf);
        s.save()
    }

    fn revert(&self, _game: &GameInstall, journal: &mut Journal) -> Result<()> {
        journal.restore(self.info.id)
    }
}

// ---- file replacement in the install ------------------------------------------------------------

/// Replace one install file with embedded bytes; the original is backed up per game build.
pub struct FileReplace {
    pub info: TweakInfo,
    pub rel: String,
    pub bytes: &'static [u8],
}

impl FileReplace {
    fn is_ours(&self, path: &Path) -> bool {
        util::sha256_file(path).is_ok_and(|h| h == util::sha256_bytes(self.bytes))
    }
}

impl Tweak for FileReplace {
    fn info(&self) -> TweakInfo { self.info.clone() }

    fn state(&self, game: &GameInstall) -> TweakState {
        let p = game.dir.join(&self.rel);
        if !p.is_file() {
            TweakState::Unavailable("File not found in the game folder.".into())
        } else if self.is_ours(&p) {
            TweakState::On
        } else {
            TweakState::Off
        }
    }

    fn apply(&self, game: &GameInstall, journal: &mut Journal, _value: Option<i64>) -> Result<()> {
        let id = self.info.id;
        let p = game.dir.join(&self.rel);
        game.ensure_closed()?;
        if !p.is_file() {
            bail!("{} not found", p.display());
        }
        if self.is_ours(&p) {
            return Ok(());
        }
        // A backup from an older build whose file Steam has since replaced is stale.
        if journal.has(id) {
            journal.forget(id)?;
        }
        journal.remember_file(id, &game.build, &p)?;
        util::write_atomic(&p, self.bytes)
    }

    fn revert(&self, game: &GameInstall, journal: &mut Journal) -> Result<()> {
        let id = self.info.id;
        if !journal.has(id) {
            return Ok(());
        }
        game.ensure_closed()?;
        let p = game.dir.join(&self.rel);
        if !self.is_ours(&p) {
            // Steam (or the user) already put a different file there: never restore over it.
            return journal.forget(id);
        }
        journal.restore(id)
    }
}

// ---- AdditionalOptions.aop toggle -----------------------------------------------------------------

/// One .aop record set to `on`; the original value is journaled under the tweak id.
pub struct AopToggle {
    pub info: TweakInfo,
    pub key: &'static str,
    pub on: i64,
    /// The game's default, written when turning off a value set outside SenseiDE.
    pub off: i64,
}

impl Tweak for AopToggle {
    fn info(&self) -> TweakInfo { self.info.clone() }

    fn state(&self, game: &GameInstall) -> TweakState {
        match crate::profile::get_key(game, self.key) {
            Ok(Some(v)) if v == self.on => TweakState::On,
            Ok(Some(_)) => TweakState::Off,
            Ok(None) => TweakState::Unavailable("Start the game once so it creates this option.".into()),
            Err(e) => TweakState::Unavailable(format!("{e:#}")),
        }
    }

    fn apply(&self, game: &GameInstall, journal: &mut Journal, _value: Option<i64>) -> Result<()> {
        crate::profile::set_key(game, journal, self.info.id, self.key, self.on)
    }

    fn revert(&self, _game: &GameInstall, journal: &mut Journal) -> Result<()> {
        journal.restore(self.info.id)
    }

    fn can_reset(&self) -> bool {
        true
    }

    fn reset(&self, game: &GameInstall, _journal: &Journal) -> Result<()> {
        crate::profile::set_key_unjournaled(game, self.key, self.off)
    }
}

// ---- heavy battle particle atlases -------------------------------------------------------------

const BATTLE_NOTE_PREFIX: &str = "atlas:";

/// Disables [`crate::effects::is_battle_effect`] atlases. Remembers which ones it emptied, so
/// revert restores only those (not atlases the user turned off on the Effects page).
pub struct BattleEffects {
    pub info: TweakInfo,
}

impl BattleEffects {
    /// Atlases this tweak emptied (from its journal notes).
    pub fn disabled_by_tweak(journal: &Journal, id: &str) -> Vec<String> {
        journal
            .entry(id)
            .map(|e| {
                e.saved
                    .iter()
                    .filter_map(|s| match s {
                        Saved::Note { key, .. } => key.strip_prefix(BATTLE_NOTE_PREFIX).map(str::to_string),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl Tweak for BattleEffects {
    fn info(&self) -> TweakInfo { self.info.clone() }

    fn state(&self, game: &GameInstall) -> TweakState {
        match crate::effects::battle_effects(game) {
            Ok(set) if set.is_empty() => TweakState::Unavailable("No battle effect files in this game version.".into()),
            Ok(set) => {
                let off = set.iter().filter(|(_, size)| *size == 0).count();
                if off == set.len() {
                    TweakState::On
                } else if off == 0 {
                    TweakState::Off
                } else {
                    TweakState::Partial(format!("{off} of {} effects off", set.len()))
                }
            }
            Err(e) => TweakState::Unavailable(format!("{e:#}")),
        }
    }

    fn apply(&self, game: &GameInstall, journal: &mut Journal, _value: Option<i64>) -> Result<()> {
        game.ensure_closed()?;
        let id = self.info.id;
        let todo: Vec<String> = crate::effects::battle_effects(game)?.into_iter().filter(|(_, size)| *size > 0).map(|(f, _)| f).collect();
        for f in &todo {
            journal.remember_note(id, &game.build, &format!("{BATTLE_NOTE_PREFIX}{f}"), "")?;
        }
        crate::effects::disable(game, journal, &todo)
    }

    fn revert(&self, game: &GameInstall, journal: &mut Journal) -> Result<()> {
        let id = self.info.id;
        if !journal.has(id) {
            return Ok(());
        }
        game.ensure_closed()?;
        crate::effects::prune_stale(game, journal)?;
        let names: Vec<String> =
            Self::disabled_by_tweak(journal, id).into_iter().filter(|f| journal.has(&crate::effects::tweak_id(f))).collect();
        crate::effects::restore(game, journal, &names)?;
        journal.forget(id)
    }
}

// ---- Steam overlay (localconfig.vdf) --------------------------------------------------------------

pub struct SteamOverlay {
    pub info: TweakInfo,
}

impl SteamOverlay {
    fn path(game: &GameInstall) -> Result<PathBuf> {
        if game.source != crate::game::Source::Steam {
            bail!("Only for the Steam version of the game.");
        }
        crate::launch::localconfig_path(game).filter(|p| p.is_file()).context("Steam user settings (localconfig.vdf) not found.")
    }
}

impl Tweak for SteamOverlay {
    fn info(&self) -> TweakInfo { self.info.clone() }

    fn state(&self, game: &GameInstall) -> TweakState {
        let p = match Self::path(game) {
            Ok(p) => p,
            Err(e) => return TweakState::Unavailable(format!("{e:#}")),
        };
        match std::fs::read_to_string(&p).map_err(anyhow::Error::from).and_then(|t| crate::launch::get_app_value(&t, "OverlayAppEnable")) {
            Ok(Some(v)) if v == "0" => TweakState::On,
            Ok(_) => TweakState::Off,
            Err(e) => TweakState::Unavailable(format!("{e:#}")),
        }
    }

    fn apply(&self, game: &GameInstall, journal: &mut Journal, _value: Option<i64>) -> Result<()> {
        let p = Self::path(game)?;
        crate::launch::write_app_value_at(&p, &game.build, journal, self.info.id, "OverlayAppEnable", "0")
    }

    fn revert(&self, _game: &GameInstall, journal: &mut Journal) -> Result<()> {
        journal.restore(self.info.id)
    }
}

// ---- one "key=value;" item in a global REG_SZ ---------------------------------------------------

/// Sets one item of a "k=v;k=v;" string value (e.g. DirectXUserGlobalSettings), keeping the
/// others; revert puts back only that item.
pub struct GlobalKv {
    pub info: TweakInfo,
    pub key: String,
    pub name: String,
    pub item: &'static str,
    pub value: &'static str,
    /// Unavailable on Windows builds below this.
    pub min_windows_build: Option<u32>,
}

impl GlobalKv {
    fn check_windows(&self) -> Result<()> {
        if let Some(min) = self.min_windows_build {
            if util::windows_build().is_none_or(|b| b < min) {
                bail!("Needs Windows 11.");
            }
        }
        Ok(())
    }
    fn read(&self) -> Result<Option<String>> {
        reg::read_string(Hive::CurrentUser, &self.key, &self.name)
    }
    fn write(&self, v: Option<String>) -> Result<()> {
        match v {
            Some(s) => reg::write(Hive::CurrentUser, &self.key, &self.name, &RegData::Sz(s)),
            None => reg::delete_value(Hive::CurrentUser, &self.key, &self.name),
        }
    }
}

impl Tweak for GlobalKv {
    fn info(&self) -> TweakInfo { self.info.clone() }

    fn state(&self, _game: &GameInstall) -> TweakState {
        if let Err(e) = self.check_windows() {
            return TweakState::Unavailable(format!("{e:#}"));
        }
        match self.read() {
            Ok(v) if gpu_pref_get(v.as_deref(), self.item).as_deref() == Some(self.value) => TweakState::On,
            Ok(_) => TweakState::Off,
            Err(e) => TweakState::Unavailable(format!("{e:#}")),
        }
    }

    fn apply(&self, game: &GameInstall, journal: &mut Journal, _value: Option<i64>) -> Result<()> {
        self.check_windows()?;
        journal.remember_reg(self.info.id, &game.build, "HKCU", &self.key, &self.name)?;
        let cur = self.read()?;
        self.write(gpu_pref_set(cur.as_deref(), self.item, Some(self.value)))
    }

    fn revert(&self, _game: &GameInstall, journal: &mut Journal) -> Result<()> {
        let id = self.info.id;
        let Some(entry) = journal.entry(id) else { return Ok(()) };
        let original = entry.saved.iter().find_map(|s| match s {
            Saved::Reg { original, .. } => Some(original.clone()),
            _ => None,
        });
        let Some(original) = original else { return journal.forget(id) };
        let orig = match original {
            Some(RegData::Sz(s)) | Some(RegData::ExpandSz(s)) => Some(s),
            _ => None,
        };
        let cur = self.read()?;
        self.write(gpu_pref_set(cur.as_deref(), self.item, gpu_pref_get(orig.as_deref(), self.item).as_deref()))?;
        journal.forget(id)
    }

    fn can_reset(&self) -> bool {
        true
    }

    /// Takes out only this item; the other items stay.
    fn reset(&self, _game: &GameInstall, _journal: &Journal) -> Result<()> {
        self.check_windows()?;
        let cur = self.read()?;
        self.write(gpu_pref_set(cur.as_deref(), self.item, None))
    }
}

// ---- "while playing" watcher flags ----------------------------------------------------------------

const WATCH_FLAG_NOTE: &str = "watch_flag";

#[derive(Serialize, Deserialize)]
struct WatchFlagNote {
    flag: String,
    prev: bool,
}

/// Turns on one watcher option in settings.json (the watcher does the work while the game
/// runs). After apply/revert, pass the settings to a running watcher (`WatcherHandle::update`).
pub struct WatchFlag {
    pub info: TweakInfo,
    /// Settings field name, see [`Settings::watch_flag_mut`].
    pub flag: &'static str,
    /// Settings folder; `None` = %APPDATA%\SenseiDE.
    pub root: Option<PathBuf>,
}

impl Tweak for WatchFlag {
    fn info(&self) -> TweakInfo { self.info.clone() }

    fn state(&self, _game: &GameInstall) -> TweakState {
        match Settings::load(self.root.as_deref()).map(|s| s.watch_flag(self.flag)) {
            Ok(Some(true)) => TweakState::On,
            Ok(_) => TweakState::Off,
            Err(e) => TweakState::Unavailable(format!("{e:#}")),
        }
    }

    fn apply(&self, game: &GameInstall, journal: &mut Journal, _value: Option<i64>) -> Result<()> {
        let mut s = Settings::load(Some(&journal.root))?;
        let prev = s.watch_flag(self.flag).context("unknown watcher option")?;
        let note = WatchFlagNote { flag: self.flag.into(), prev };
        journal.remember_note(self.info.id, &game.build, WATCH_FLAG_NOTE, &serde_json::to_string(&note)?)?;
        if let Some(f) = s.watch_flag_mut(self.flag) {
            *f = true;
        }
        s.save()
    }

    fn revert(&self, _game: &GameInstall, journal: &mut Journal) -> Result<()> {
        journal.restore(self.info.id)
    }

    fn can_reset(&self) -> bool {
        true
    }

    fn reset(&self, _game: &GameInstall, journal: &Journal) -> Result<()> {
        let mut s = Settings::load(Some(self.root.as_deref().unwrap_or(&journal.root)))?;
        if let Some(f) = s.watch_flag_mut(self.flag) {
            *f = false;
        }
        s.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reg::tests::TestKey;

    fn game(dir: &Path) -> GameInstall {
        GameInstall { dir: dir.to_path_buf(), profile_dir: None, steam_id: None, build: "1.0".into(), steam_dir: None, source: crate::game::Source::Manual }
    }

    fn test_info(id: TweakId) -> TweakInfo {
        info(id, "t", "t", Category::System, Safety::SystemOnly, "gauge", "Low", false, Some((30, 100, 5, 75)))
    }

    #[test]
    fn layers_flag_editing() {
        assert_eq!(layers_edit(None, &["DISABLEDXMAXIMIZEDWINDOWEDMODE"], &[]).as_deref(), Some("~ DISABLEDXMAXIMIZEDWINDOWEDMODE"));
        assert_eq!(layers_edit(Some("~ RUNASADMIN"), &["HIGHDPIAWARE"], &[]).as_deref(), Some("~ RUNASADMIN HIGHDPIAWARE"));
        assert_eq!(layers_edit(Some("~ RUNASADMIN highdpiaware"), &["HIGHDPIAWARE"], &[]).as_deref(), Some("~ RUNASADMIN highdpiaware"));
        assert_eq!(layers_edit(Some("~ DPIUNAWARE WIN7RTM"), &["HIGHDPIAWARE"], &["DPIUNAWARE", "GDIDPISCALING"]).as_deref(), Some("~ WIN7RTM HIGHDPIAWARE"));
        assert_eq!(layers_edit(Some("~ HIGHDPIAWARE"), &[], &["HIGHDPIAWARE"]), None);
        assert_eq!(layers_edit(Some("RUNASADMIN  HIGHDPIAWARE"), &[], &["HIGHDPIAWARE"]).as_deref(), Some("RUNASADMIN"));
        assert_eq!(layers_parse("~DISABLEDXMAXIMIZEDWINDOWEDMODE"), (true, vec!["DISABLEDXMAXIMIZEDWINDOWEDMODE".to_string()]));
        // Substrings are not flags.
        assert!(!layers_has(Some("~ NOTHIGHDPIAWARE"), "HIGHDPIAWARE"));
    }

    #[test]
    fn gpu_pref_editing() {
        assert_eq!(gpu_pref_set(None, "GpuPreference", Some("2")).as_deref(), Some("GpuPreference=2;"));
        let s = "SwapEffectUpgradeEnable=1;GpuPreference=1;";
        assert_eq!(gpu_pref_set(Some(s), "GpuPreference", Some("2")).as_deref(), Some("SwapEffectUpgradeEnable=1;GpuPreference=2;"));
        assert_eq!(gpu_pref_set(Some("GpuPreference=2;"), "GpuPreference", None), None);
        assert_eq!(gpu_pref_get(Some(s), "gpupreference").as_deref(), Some("1"));
    }

    #[test]
    fn two_layer_tweaks_undo_in_any_order() {
        let k = TestKey::new("layers");
        let d = tempfile::tempdir().unwrap();
        let g = game(d.path());
        let mut j = Journal::open(Some(d.path().join("app"))).unwrap();
        let fso = ExeString { info: test_info("t_fso"), key: k.0.clone(), kind: ExeStringKind::Layer { flag: "DISABLEDXMAXIMIZEDWINDOWEDMODE", conflicts: &[] } };
        let dpi = ExeString { info: test_info("t_dpi"), key: k.0.clone(), kind: ExeStringKind::Layer { flag: "HIGHDPIAWARE", conflicts: &["DPIUNAWARE"] } };
        let name = g.exe().to_string_lossy().into_owned();
        reg::write(Hive::CurrentUser, &k.0, &name, &RegData::Sz("~ RUNASADMIN DPIUNAWARE".into())).unwrap();

        fso.apply(&g, &mut j, None).unwrap();
        dpi.apply(&g, &mut j, None).unwrap();
        dpi.apply(&g, &mut j, None).unwrap();
        assert_eq!(fso.state(&g), TweakState::On);
        assert_eq!(dpi.state(&g), TweakState::On);
        assert_eq!(reg::read_string(Hive::CurrentUser, &k.0, &name).unwrap().as_deref(), Some("~ RUNASADMIN DISABLEDXMAXIMIZEDWINDOWEDMODE HIGHDPIAWARE"));

        fso.revert(&g, &mut j).unwrap(); // first applied, undone first: must keep the DPI flag
        assert_eq!(reg::read_string(Hive::CurrentUser, &k.0, &name).unwrap().as_deref(), Some("~ RUNASADMIN HIGHDPIAWARE"));
        dpi.revert(&g, &mut j).unwrap();
        assert_eq!(reg::read_string(Hive::CurrentUser, &k.0, &name).unwrap().as_deref(), Some("~ RUNASADMIN DPIUNAWARE"));
        assert!(j.active().is_empty());

        // From nothing: undo removes the value entirely.
        reg::delete_value(Hive::CurrentUser, &k.0, &name).unwrap();
        fso.apply(&g, &mut j, None).unwrap();
        fso.revert(&g, &mut j).unwrap();
        assert_eq!(reg::read(Hive::CurrentUser, &k.0, &name).unwrap(), None);
    }

    #[test]
    fn reg_toggle_and_number_round_trip() {
        let k = TestKey::new("toggle");
        let d = tempfile::tempdir().unwrap();
        let g = game(d.path());
        let mut j = Journal::open(Some(d.path().join("app"))).unwrap();
        let sub = format!(r"{}\Deep\PerfOptions", k.0);
        let t = RegToggle {
            info: test_info("t_toggle"),
            values: vec![RegVal::new(Hive::CurrentUser, &k.0, "A", RegData::Dword(0)), RegVal::new(Hive::CurrentUser, &sub, "CpuPriorityClass", RegData::Dword(3))],
        };
        reg::write(Hive::CurrentUser, &k.0, "A", &RegData::Dword(1)).unwrap();
        assert_eq!(t.state(&g), TweakState::Off);
        t.apply(&g, &mut j, None).unwrap();
        t.apply(&g, &mut j, None).unwrap();
        assert_eq!(t.state(&g), TweakState::On);
        t.revert(&g, &mut j).unwrap();
        assert_eq!(reg::read(Hive::CurrentUser, &k.0, "A").unwrap(), Some(RegData::Dword(1)));
        assert!(!reg::key_exists(Hive::CurrentUser, &format!(r"{}\Deep", k.0)).unwrap(), "created keys are removed");

        let n = RegNumber { info: test_info("t_num"), hive: Hive::CurrentUser, key: k.0.clone(), name: "Scale".into() };
        reg::write(Hive::CurrentUser, &k.0, "Scale", &RegData::Dword(100)).unwrap();
        n.apply(&g, &mut j, Some(10)).unwrap(); // clamped to 30
        assert_eq!(n.state(&g), TweakState::Value(30));
        n.apply(&g, &mut j, None).unwrap(); // default 75, original stays 100
        assert_eq!(n.state(&g), TweakState::Value(75));
        n.revert(&g, &mut j).unwrap();
        assert_eq!(n.state(&g), TweakState::Value(100));
    }

    #[test]
    fn reset_turns_off_a_value_set_outside_senseide() {
        let k = TestKey::new("reset");
        let d = tempfile::tempdir().unwrap();
        let g = game(d.path());
        let j = Journal::open(Some(d.path().join("app"))).unwrap();
        let t = RegToggle {
            info: test_info("t_reset"),
            values: vec![
                RegVal::new(Hive::CurrentUser, &k.0, "Particles", RegData::Dword(0)).off(RegData::Dword(1)),
                RegVal::new(Hive::CurrentUser, &k.0, "Unsharp", RegData::Dword(0)).off(RegData::Dword(0)),
            ],
        };
        reg::write(Hive::CurrentUser, &k.0, "Particles", &RegData::Dword(0)).unwrap();
        reg::write(Hive::CurrentUser, &k.0, "Unsharp", &RegData::Dword(0)).unwrap();
        assert_eq!(t.state(&g), TweakState::On);
        assert!(t.can_reset());
        t.reset(&g, &j).unwrap();
        assert_eq!(t.state(&g), TweakState::Off);
        assert_eq!(reg::read(Hive::CurrentUser, &k.0, "Particles").unwrap(), Some(RegData::Dword(1)));
        assert!(j.entry("t_reset").is_none(), "a reset is not journaled");

        let unknown = RegToggle { info: test_info("t_unknown"), values: vec![RegVal::new(Hive::CurrentUser, &k.0, "X", RegData::Dword(0))] };
        assert!(!unknown.can_reset());
        assert!(unknown.reset(&g, &j).is_err());

        let layers = ExeString { info: test_info("t_layer"), key: k.0.clone(), kind: ExeStringKind::Layer { flag: "HIGHDPIAWARE", conflicts: &[] } };
        reg::write(Hive::CurrentUser, &k.0, &g.exe().to_string_lossy(), &RegData::Sz("~ DISABLEDXMAXIMIZEDWINDOWEDMODE HIGHDPIAWARE".into())).unwrap();
        assert_eq!(layers.state(&g), TweakState::On);
        layers.reset(&g, &j).unwrap();
        assert_eq!(layers.state(&g), TweakState::Off);
        assert_eq!(reg::read_string(Hive::CurrentUser, &k.0, &g.exe().to_string_lossy()).unwrap().as_deref(), Some("~ DISABLEDXMAXIMIZEDWINDOWEDMODE"));
    }

    #[test]
    fn file_replace_backup_and_stale() {
        let d = tempfile::tempdir().unwrap();
        let mut g = game(&d.path().join("game"));
        let p = g.dir.join(SPLASH_REL);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"big original").unwrap();
        let mut j = Journal::open(Some(d.path().join("app"))).unwrap();
        let t = FileReplace { info: test_info("t_splash"), rel: SPLASH_REL.into(), bytes: LIGHT_SPLASH_BMP };
        t.apply(&g, &mut j, None).unwrap();
        t.apply(&g, &mut j, None).unwrap();
        assert_eq!(t.state(&g), TweakState::On);
        t.revert(&g, &mut j).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"big original");

        // Game update: Steam replaces the file; the old backup is dropped, never restored.
        t.apply(&g, &mut j, None).unwrap();
        g.build = "2.0".into();
        std::fs::write(&p, b"new build original").unwrap();
        assert_eq!(t.state(&g), TweakState::Off);
        t.revert(&g, &mut j).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"new build original");
        assert!(j.active().is_empty());
    }

    #[test]
    fn catalogue_is_sane() {
        let all = all();
        let mut ids: Vec<_> = all.iter().map(|t| t.info().id).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "duplicate ids");
        let icons = ["gauge", "monitor", "cpu", "lightning", "sparkle", "drop", "film", "image", "speaker", "eye-slash", "wind", "flame", "power", "rocket", "stack", "cursor", "frame-corners", "arrows-in", "timer", "shield-check", "game-controller", "sliders", "broom", "waves"];
        for t in &all {
            let i = t.info();
            assert!(icons.contains(&i.icon), "{} icon {}", i.id, i.icon);
            assert!(matches!(i.safety, Safety::RenderOnly | Safety::SystemOnly));
            assert!(matches!(i.impact, "High" | "Medium" | "Low"));
        }
        for (id, _) in low_end_preset() {
            assert!(by_id(id).is_some(), "{id}");
        }
        assert_eq!(LIGHT_SPLASH_BMP.len(), 153_718);
        assert_eq!(&LIGHT_SPLASH_BMP[..2], b"BM");
    }

    #[test]
    fn windowed_opt_string_editing() {
        let k = TestKey::new("dxglobal");
        let d = tempfile::tempdir().unwrap();
        let g = game(d.path());
        let mut j = Journal::open(Some(d.path().join("app"))).unwrap();
        let t = GlobalKv { info: test_info("t_kv"), key: k.0.clone(), name: "DirectXUserGlobalSettings".into(), item: "SwapEffectUpgradeEnable", value: "1", min_windows_build: None };
        let read = || reg::read_string(Hive::CurrentUser, &k.0, "DirectXUserGlobalSettings").unwrap();

        // Absent: apply creates it, revert deletes it.
        assert_eq!(t.state(&g), TweakState::Off);
        t.apply(&g, &mut j, None).unwrap();
        assert_eq!(read().as_deref(), Some("SwapEffectUpgradeEnable=1;"));
        assert_eq!(t.state(&g), TweakState::On);
        t.revert(&g, &mut j).unwrap();
        assert_eq!(read(), None);

        // Existing list: other items are kept, items added meanwhile survive the revert.
        reg::write(Hive::CurrentUser, &k.0, "DirectXUserGlobalSettings", &RegData::Sz("VRROptimizeEnable=0;SwapEffectUpgradeEnable=0;".into())).unwrap();
        t.apply(&g, &mut j, None).unwrap();
        t.apply(&g, &mut j, None).unwrap();
        assert_eq!(read().as_deref(), Some("VRROptimizeEnable=0;SwapEffectUpgradeEnable=1;"));
        let cur = read().unwrap();
        reg::write(Hive::CurrentUser, &k.0, "DirectXUserGlobalSettings", &RegData::Sz(format!("{cur}AutoHDREnable=1;"))).unwrap();
        t.revert(&g, &mut j).unwrap();
        assert_eq!(read().as_deref(), Some("VRROptimizeEnable=0;SwapEffectUpgradeEnable=0;AutoHDREnable=1;"));
        assert!(j.active().is_empty());
    }

    #[test]
    fn battle_effects_restore_only_their_own() {
        let d = tempfile::tempdir().unwrap();
        let g = game(&d.path().join("game"));
        let a = crate::effects::atlas_dir(&g);
        std::fs::create_dir_all(&a).unwrap();
        for f in ["fire.json", "impact_dust.json", "muzzle_handcannon.json", "blood.json", "relic_glow.json"] {
            std::fs::write(a.join(f), format!("{{\"{f}\":1}}")).unwrap();
        }
        std::fs::write(a.join("wake_front.json"), b"").unwrap(); // already empty, no backup
        let mut j = Journal::open(Some(d.path().join("app"))).unwrap();
        let t = BattleEffects { info: test_info("t_battle") };
        assert!(matches!(t.state(&g), TweakState::Partial(_)));

        // The user turned these off on the Effects page first.
        crate::effects::disable(&g, &mut j, &["impact_dust.json".into(), "blood.json".into()]).unwrap();
        t.apply(&g, &mut j, None).unwrap();
        assert_eq!(t.state(&g), TweakState::On);
        let mut mine = BattleEffects::disabled_by_tweak(&j, "t_battle");
        mine.sort();
        assert_eq!(mine, vec!["fire.json".to_string(), "muzzle_handcannon.json".to_string()]);
        assert_eq!(std::fs::read(a.join("relic_glow.json")).unwrap(), b"{\"relic_glow.json\":1}");

        t.revert(&g, &mut j).unwrap();
        assert_eq!(std::fs::read(a.join("fire.json")).unwrap(), b"{\"fire.json\":1}");
        assert_eq!(std::fs::read(a.join("muzzle_handcannon.json")).unwrap(), b"{\"muzzle_handcannon.json\":1}");
        assert_eq!(std::fs::read(a.join("impact_dust.json")).unwrap(), b"", "user's own choice stays");
        assert_eq!(std::fs::read(a.join("blood.json")).unwrap(), b"");
        assert!(j.has(&crate::effects::tweak_id("impact_dust.json")) && !j.has("t_battle"));
        assert!(matches!(t.state(&g), TweakState::Partial(_)));
    }

    #[test]
    fn steam_overlay_vdf_round_trip() {
        let cfg = "\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"813780\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LastPlayed\"\t\t\"1\"\n\t\t\t\t\t\t\"OverlayAppEnable\"\t\t\"1\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n";
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("localconfig.vdf");
        std::fs::write(&p, cfg).unwrap();
        let mut j = Journal::open(Some(d.path().join("app"))).unwrap();
        j.guard_running = false; // Steam may be running here; the file is a temp copy.
        crate::launch::write_app_value_at(&p, "b", &mut j, ids::STEAM_OVERLAY_OFF, "OverlayAppEnable", "0").unwrap();
        crate::launch::write_app_value_at(&p, "b", &mut j, ids::STEAM_OVERLAY_OFF, "OverlayAppEnable", "0").unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(crate::launch::get_app_value(&text, "OverlayAppEnable").unwrap().as_deref(), Some("0"));
        assert_eq!(text, cfg.replace("\"OverlayAppEnable\"\t\t\"1\"", "\"OverlayAppEnable\"\t\t\"0\""));
        j.restore(ids::STEAM_OVERLAY_OFF).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), cfg);

        // Missing keys are created, and removed again on undo.
        let bare = "\"UserLocalConfigStore\"\n{\n\t\"Broadcast\"\n\t{\n\t}\n}\n";
        std::fs::write(&p, bare).unwrap();
        crate::launch::write_app_value_at(&p, "b", &mut j, ids::STEAM_OVERLAY_OFF, "OverlayAppEnable", "0").unwrap();
        assert_eq!(crate::launch::get_app_value(&std::fs::read_to_string(&p).unwrap(), "OverlayAppEnable").unwrap().as_deref(), Some("0"));
        j.restore(ids::STEAM_OVERLAY_OFF).unwrap();
        assert_eq!(crate::launch::get_app_value(&std::fs::read_to_string(&p).unwrap(), "OverlayAppEnable").unwrap(), None);

        // Not offered for non-Steam installs.
        let t = SteamOverlay { info: test_info("t_overlay") };
        assert!(matches!(t.state(&game(d.path())), TweakState::Unavailable(_)));
    }

    #[test]
    fn watch_flag_and_glow_toggle() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("app");
        let mut j = Journal::open(Some(root.clone())).unwrap();
        let mut g = game(d.path());
        let t = WatchFlag { info: test_info("t_calm"), flag: "calm_background_while_playing", root: Some(root.clone()) };
        assert_eq!(t.state(&g), TweakState::Off);
        t.apply(&g, &mut j, None).unwrap();
        assert_eq!(t.state(&g), TweakState::On);
        assert!(Settings::load(Some(&root)).unwrap().calm_background_while_playing);
        j.restore_all().unwrap();
        assert_eq!(t.state(&g), TweakState::Off);

        let prof = d.path().join("7656").join("profile");
        std::fs::create_dir_all(&prof).unwrap();
        let mut raw = Vec::new();
        for r in ["CheckNumberOfOptions:2", "Glow Highlights:3", "Health Bars:1"] {
            let mut rec = vec![0u8; crate::profile::AOP_RECORD];
            rec[..r.len()].copy_from_slice(r.as_bytes());
            raw.extend(rec);
        }
        std::fs::write(prof.join(crate::profile::AOP_FILE), crate::profile::deflate(&raw).unwrap()).unwrap();
        g.profile_dir = Some(d.path().join("7656"));
        let glow = AopToggle { info: test_info("t_glow"), key: "Glow Highlights", on: 0, off: 1 };
        assert_eq!(glow.state(&g), TweakState::Off);
        glow.apply(&g, &mut j, None).unwrap();
        assert_eq!(glow.state(&g), TweakState::On);
        glow.revert(&g, &mut j).unwrap();
        assert_eq!(crate::profile::read_raw(&prof.join(crate::profile::AOP_FILE)).unwrap(), raw);
    }
}
