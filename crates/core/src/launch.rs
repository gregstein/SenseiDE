//! Game launch switches (only the ones verified to work and to be render-only) and
//! Steam's per-game LaunchOptions in userdata\<account>\config\localconfig.vdf.

use crate::game::{self, GameInstall, APP_ID};
use crate::{util, vdf, Journal, Safety};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub use crate::settings::Settings;

#[derive(Clone, Debug)]
pub struct Switch {
    /// Exactly what goes on the command line.
    pub name: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub safety: Safety,
    pub default_on: bool,
}

const PENDING: &str = " (pending verification: offline only until confirmed render-only)";

/// The switch table. Only `RenderOnly` switches are offered for online play.
pub const SWITCHES: &[Switch] = &[
    Switch {
        name: "SKIPINTRO",
        title: "Skip intro movies",
        summary: "Goes straight to the main menu instead of playing the logo videos. No game files are touched.",
        safety: Safety::RenderOnly,
        default_on: true,
    },
    // Tested on build 101.103.57257 (docs/PERFORMANCE.md): most switches are ignored by
    // retail builds. NOVSYNC,
    // NOTERRAINSOUND, NOFOOTPRINTS, FORCE_SINGLE_UPDATE_PER_RENDER, SKIPSYNCSAVE and
    // NORECORDING are all ignored, so they are not offered. NO_FPS_THROTTLE
    // is live but raises CPU/GPU load, the opposite of what low-end PCs need.
];

/// The note shown after a switch's summary when it is not cleared yet.
pub fn pending_note(s: &Switch) -> &'static str {
    if s.safety == Safety::OfflineOnly { PENDING } else { "" }
}

pub fn switch(name: &str) -> Option<&'static Switch> {
    SWITCHES.iter().find(|s| s.name.eq_ignore_ascii_case(name))
}

/// Known switches only, in table order, no duplicates.
pub fn sanitize(switches: &[String]) -> Vec<&'static str> {
    SWITCHES.iter().filter(|s| switches.iter().any(|x| x.eq_ignore_ascii_case(s.name))).map(|s| s.name).collect()
}

/// "SKIPINTRO NOVSYNC" for the chosen switches.
pub fn command_line(switches: &[String]) -> String {
    sanitize(switches).join(" ")
}

/// Start the game through Steam with these switches.
/// `<steam>\steam.exe -applaunch 813780 <switches>`, else `steam://rungameid/813780` (no switches).
pub fn play(game: &GameInstall, switches: &[String]) -> Result<()> {
    let args = sanitize(switches);
    if game.source == crate::game::Source::Xbox {
        // Xbox app installs can be started from the exe (switches work); fall back to the
        // Store entry point, which cannot take switches.
        let started = std::process::Command::new(game.exe()).current_dir(&game.dir).args(&args).spawn();
        if started.is_ok() {
            return Ok(());
        }
        return open_url(&format!(r"shell:AppsFolder\{}!App", crate::game::STORE_FAMILY));
    }
    if let Some(exe) = game.steam_dir.as_ref().map(|d| d.join("steam.exe")).filter(|p| p.is_file()) {
        std::process::Command::new(&exe)
            .arg("-applaunch")
            .arg(APP_ID.to_string())
            .args(&args)
            .spawn()
            .with_context(|| format!("starting {}", exe.display()))?;
        return Ok(());
    }
    open_url(&format!("steam://rungameid/{APP_ID}"))
}

fn open_url(url: &str) -> Result<()> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let op = util::wide("open");
    let u = util::wide(url);
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), u.as_ptr(), std::ptr::null(), std::ptr::null(), 1 /* SW_SHOWNORMAL */) };
    if r as isize <= 32 {
        bail!("could not open {url} (is Steam installed?)");
    }
    Ok(())
}

// ---- Steam LaunchOptions ----------------------------------------------------------------------

/// Journal id for the LaunchOptions change.
pub const LAUNCH_OPTIONS_TWEAK: &str = "steam_launch_options";
pub(crate) const LAUNCH_OPTIONS_NOTE: &str = "steam_launch_options";

const APP_PATH: [&str; 5] = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"];

pub fn localconfig_path(game: &GameInstall) -> Option<PathBuf> {
    let acct = game.account_id()?;
    Some(game.steam_dir.as_ref()?.join("userdata").join(acct.to_string()).join("config").join("localconfig.vdf"))
}

/// A value under UserLocalConfigStore/Software/Valve/Steam/apps/813780 in localconfig.vdf.
pub fn get_app_value(text: &str, key: &str) -> Result<Option<String>> {
    let root = vdf::parse(text)?;
    let mut path: Vec<&str> = APP_PATH.to_vec();
    let id = APP_ID.to_string();
    path.push(&id);
    path.push(key);
    Ok(root.path(&path).and_then(vdf::Value::as_str).map(str::to_string))
}

/// Return the text with that app value set (None or "" removes it), creating missing keys.
/// Everything else is kept as it was.
pub fn set_app_value(text: &str, key: &str, value: Option<&str>) -> Result<String> {
    let mut root = vdf::parse(text)?;
    if root.0.is_empty() {
        bail!("localconfig.vdf is empty");
    }
    let mut o = &mut root;
    for k in APP_PATH {
        o = o.obj_mut_or_insert(k);
    }
    let app = o.obj_mut_or_insert(&APP_ID.to_string());
    match value.filter(|v| !v.is_empty()) {
        Some(v) => app.set_str(key, v),
        None => {
            app.remove(key);
        }
    }
    Ok(vdf::to_string(&root))
}

/// LaunchOptions for AoE2 in a localconfig.vdf text.
pub fn get_launch_options(text: &str) -> Result<Option<String>> {
    get_app_value(text, "LaunchOptions")
}

/// Return the text with AoE2's LaunchOptions set (None or "" removes it). Everything else is kept.
pub fn set_launch_options(text: &str, value: Option<&str>) -> Result<String> {
    set_app_value(text, "LaunchOptions", value)
}

pub(crate) const APP_VALUE_NOTE: &str = "steam_app_value";

#[derive(Serialize, Deserialize)]
struct AppValueNote {
    path: PathBuf,
    key: String,
    original: Option<String>,
}

/// Set one AoE2 app value in localconfig.vdf, journaling the original under `journal_id`.
/// Refused while Steam runs (it rewrites the file when it exits).
pub(crate) fn write_app_value_at(p: &std::path::Path, build: &str, journal: &mut Journal, journal_id: &str, key: &str, value: &str) -> Result<()> {
    if journal.guard_running && game::is_steam_running() {
        bail!("Close Steam first: it overwrites this setting when it exits.");
    }
    let text = std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?;
    let note = AppValueNote { path: p.to_path_buf(), key: key.into(), original: get_app_value(&text, key)? };
    journal.remember_note(journal_id, build, APP_VALUE_NOTE, &serde_json::to_string(&note)?)?;
    util::write_atomic(p, set_app_value(&text, key, Some(value))?.as_bytes())
}

/// Journal restore hook for [`write_app_value_at`].
pub(crate) fn restore_app_value_note(value: &str, check_steam: bool) -> Result<()> {
    let n: AppValueNote = serde_json::from_str(value)?;
    if !n.path.is_file() {
        return Ok(());
    }
    if check_steam && game::is_steam_running() {
        bail!("Close Steam first to restore the original Steam setting.");
    }
    let text = std::fs::read_to_string(&n.path)?;
    util::write_atomic(&n.path, set_app_value(&text, &n.key, n.original.as_deref())?.as_bytes())
}

pub fn read_launch_options(game: &GameInstall) -> Result<Option<String>> {
    let p = localconfig_path(game).context("Steam user folder not found")?;
    let text = std::fs::read_to_string(&p).with_context(|| format!("reading {}", p.display()))?;
    get_launch_options(&text)
}

#[derive(Serialize, Deserialize)]
struct LaunchNote {
    path: PathBuf,
    original: Option<String>,
}

/// Set Steam's LaunchOptions for AoE2. Steam must be closed (it rewrites the file on exit).
/// The original value is journaled once; undo with `journal.restore(LAUNCH_OPTIONS_TWEAK)`.
pub fn write_launch_options(game: &GameInstall, journal: &mut Journal, value: &str) -> Result<()> {
    let p = localconfig_path(game).context("Steam user folder not found")?;
    write_launch_options_at(&p, &game.build, journal, value)
}

pub(crate) fn write_launch_options_at(p: &std::path::Path, build: &str, journal: &mut Journal, value: &str) -> Result<()> {
    if journal.guard_running && game::is_steam_running() {
        bail!("Close Steam first: it overwrites launch options when it exits.");
    }
    let text = std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?;
    let new = set_launch_options(&text, Some(value))?;
    let note = LaunchNote { path: p.to_path_buf(), original: get_launch_options(&text)? };
    journal.remember_note(LAUNCH_OPTIONS_TWEAK, build, LAUNCH_OPTIONS_NOTE, &serde_json::to_string(&note)?)?;
    util::write_atomic(p, new.as_bytes())
}

/// Journal restore hook: put the original LaunchOptions back.
pub(crate) fn restore_launch_options_note(value: &str, check_steam: bool) -> Result<()> {
    let note: LaunchNote = serde_json::from_str(value)?;
    if !note.path.is_file() {
        return Ok(());
    }
    if check_steam && game::is_steam_running() {
        bail!("Close Steam first to restore the original launch options.");
    }
    let text = std::fs::read_to_string(&note.path)?;
    util::write_atomic(&note.path, set_launch_options(&text, note.original.as_deref())?.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"813780\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LastPlayed\"\t\t\"1\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n";

    #[test]
    fn switch_table() {
        assert_eq!(command_line(&["skipintro".into(), "BOGUS".into(), "SKIPINTRO".into()]), "SKIPINTRO");
        assert_eq!(switch("SKIPINTRO").unwrap().safety, Safety::RenderOnly);
        assert!(SWITCHES.iter().filter(|s| s.name != "SKIPINTRO").all(|s| s.safety == Safety::OfflineOnly && !s.default_on));
    }

    #[test]
    fn launch_options_edit() {
        assert_eq!(get_launch_options(CFG).unwrap(), None);
        let t = set_launch_options(CFG, Some("SKIPINTRO")).unwrap();
        assert_eq!(get_launch_options(&t).unwrap().as_deref(), Some("SKIPINTRO"));
        assert!(t.contains("\"LastPlayed\"\t\t\"1\""));
        let back = set_launch_options(&t, None).unwrap();
        assert_eq!(back, CFG);
    }

    #[test]
    fn launch_options_journaled() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("localconfig.vdf");
        std::fs::write(&p, set_launch_options(CFG, Some("-nostartup")).unwrap()).unwrap();
        let mut j = Journal::open(Some(d.path().join("app"))).unwrap();
        j.guard_running = false; // Steam may be running on the test machine; the file is a copy.
        write_launch_options_at(&p, "b", &mut j, "SKIPINTRO").unwrap();
        write_launch_options_at(&p, "b", &mut j, "SKIPINTRO NOVSYNC").unwrap();
        assert_eq!(get_launch_options(&std::fs::read_to_string(&p).unwrap()).unwrap().as_deref(), Some("SKIPINTRO NOVSYNC"));
        j.restore(LAUNCH_OPTIONS_TWEAK).unwrap();
        assert_eq!(get_launch_options(&std::fs::read_to_string(&p).unwrap()).unwrap().as_deref(), Some("-nostartup"));
    }

    #[test]
    fn real_localconfig_round_trip_if_present() {
        // Read-only: a copy of this PC's localconfig.vdf, if Steam and the game are installed.
        let Ok(g) = GameInstall::detect(None) else { return };
        let Some(p) = localconfig_path(&g).filter(|p| p.is_file()) else { return };
        let text = std::fs::read_to_string(&p).unwrap();
        let parsed = vdf::parse(&text).unwrap();
        assert_eq!(vdf::parse(&vdf::to_string(&parsed)).unwrap(), parsed);
        let edited = set_launch_options(&text, Some("SKIPINTRO")).unwrap();
        assert_eq!(get_launch_options(&edited).unwrap().as_deref(), Some("SKIPINTRO"));
    }
}
