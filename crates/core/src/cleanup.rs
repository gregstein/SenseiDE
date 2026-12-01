//! Clean up: files the game leaves behind that only take disk space. Everything goes to the
//! Recycle Bin (so it can be restored from there), nothing in the game folder is touched, and
//! the newest log session and every replay younger than the chosen age are kept.

use crate::mods::recycle;
use crate::util::tree_size;
use crate::GameInstall;
use anyhow::Result;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// `%LOCALAPPDATA%\CrashDumps\AoE2DE*.dmp` (often 20 MB to 1 GB each).
    CrashDumps,
    /// Windows Error Reporting folders for AoE2DE (`%LOCALAPPDATA%\Microsoft\Windows\WER`).
    CrashReports,
    /// `Games\Age of Empires 2 DE\logs`: every session folder but the newest, and SlowLogs.
    Logs,
    /// `.aoe2record` files in the savegame folder older than the chosen age.
    OldReplays,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::OldReplays, Kind::CrashDumps, Kind::CrashReports, Kind::Logs];

    pub fn title(self) -> &'static str {
        match self {
            Kind::CrashDumps => "Crash dumps",
            Kind::CrashReports => "Crash reports",
            Kind::Logs => "Old game logs",
            Kind::OldReplays => "Old replays",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            Kind::CrashDumps => "Memory snapshots Windows saves when the game crashes. Only useful for a bug report.",
            Kind::CrashReports => "Windows Error Reporting copies of game crashes, already sent or never needed.",
            Kind::Logs => "Start-up and slow-frame logs from earlier sessions. The newest session is kept.",
            Kind::OldReplays => "Recorded games you have not opened in a while. Saved games are never touched.",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Group {
    pub kind: Kind,
    pub items: Vec<PathBuf>,
    pub bytes: u64,
    /// The folder these items live in (for "Open"), if it exists.
    pub folder: Option<PathBuf>,
}

/// Where each kind of file lives.
pub fn folder(game: &GameInstall, kind: Kind) -> Option<PathBuf> {
    let la = local_appdata();
    let profile = game.profile_dir.clone();
    let p = match kind {
        Kind::CrashDumps => la?.join("CrashDumps"),
        Kind::CrashReports => la?.join("Microsoft").join("Windows").join("WER").join("ReportArchive"),
        Kind::Logs => profile?.parent()?.join("logs"),
        Kind::OldReplays => profile?.join("savegame"),
    };
    p.is_dir().then_some(p)
}

fn local_appdata() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).collect()).unwrap_or_default()
}

fn name_lower(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// Crash dumps of the game in a CrashDumps folder.
pub fn crash_dumps_in(dir: &Path) -> Vec<PathBuf> {
    entries(dir)
        .into_iter()
        .filter(|p| p.is_file())
        .filter(|p| {
            let n = name_lower(p);
            n.starts_with("aoe2de") && n.ends_with(".dmp")
        })
        .collect()
}

/// WER report folders for the game (ReportArchive and ReportQueue).
pub fn crash_reports_in(wer: &Path) -> Vec<PathBuf> {
    ["ReportArchive", "ReportQueue"]
        .iter()
        .flat_map(|sub| entries(&wer.join(sub)))
        .filter(|p| p.is_dir() && name_lower(p).contains("aoe2de"))
        .collect()
}

/// Every session folder in `logs` except the newest one, plus the SlowLog files.
pub fn old_logs_in(logs: &Path) -> Vec<PathBuf> {
    let mut sessions: Vec<PathBuf> = entries(logs).into_iter().filter(|p| p.is_dir() && name_lower(p) != "slowlog").collect();
    // Session folders are named by date ("2026.11.30-2211.55"), so the name sorts by time.
    sessions.sort();
    sessions.pop();
    let slow = entries(&logs.join("SlowLog")).into_iter().filter(|p| p.is_file());
    sessions.into_iter().chain(slow).collect()
}

/// Replays (`.aoe2record`, any subfolder) last changed more than `days` ago.
pub fn old_replays_in(savegame: &Path, days: u32, now: SystemTime) -> Vec<PathBuf> {
    let cutoff = now.checked_sub(Duration::from_secs(days as u64 * 86_400));
    walkdir::WalkDir::new(savegame)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file() && name_lower(e.path()).ends_with(".aoe2record"))
        .map(|e| e.into_path())
        .filter(|p| matches!((modified(p), cutoff), (Some(m), Some(c)) if m < c))
        .collect()
}

fn group(kind: Kind, items: Vec<PathBuf>, folder: Option<PathBuf>) -> Group {
    let bytes = items.iter().map(|p| tree_size(p)).sum();
    Group { kind, items, bytes, folder }
}

/// Everything that can be cleaned now. Groups with nothing in them are still returned (so the
/// page can say "nothing to clean").
pub fn scan(game: &GameInstall, replay_days: u32) -> Vec<Group> {
    let la = local_appdata();
    let profile = game.profile_dir.clone();
    Kind::ALL
        .iter()
        .map(|&k| {
            let items = match k {
                Kind::CrashDumps => la.as_ref().map(|d| crash_dumps_in(&d.join("CrashDumps"))).unwrap_or_default(),
                Kind::CrashReports => la.as_ref().map(|d| crash_reports_in(&d.join("Microsoft").join("Windows").join("WER"))).unwrap_or_default(),
                Kind::Logs => profile.as_ref().and_then(|p| p.parent()).map(|root| old_logs_in(&root.join("logs"))).unwrap_or_default(),
                Kind::OldReplays => profile.as_ref().map(|p| old_replays_in(&p.join("savegame"), replay_days, SystemTime::now())).unwrap_or_default(),
            };
            group(k, items, folder(game, k))
        })
        .collect()
}

/// Moves the given files and folders to the Recycle Bin. Only paths from [`scan`] should be
/// passed; anything that no longer exists is skipped.
pub fn clean(items: &[PathBuf]) -> Result<()> {
    let existing: Vec<PathBuf> = items.iter().filter(|p| p.exists()).cloned().collect();
    recycle(&existing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    #[test]
    fn logs_keep_newest_session() {
        let d = tempfile::tempdir().unwrap();
        let logs = d.path();
        touch(&logs.join("2026.11.30-2211.55").join("Main.txt"));
        touch(&logs.join("2026.11.30-2233.15").join("Main.txt"));
        touch(&logs.join("SlowLog").join("SlowLog_1.txt"));
        touch(&logs.join("Age2SessionData.txt"));
        let mut got: Vec<String> = old_logs_in(logs).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        got.sort();
        assert_eq!(got, ["2026.11.30-2211.55", "SlowLog_1.txt"]);
    }

    #[test]
    fn only_game_dumps() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("AoE2DE_s.exe.19852.dmp"));
        touch(&d.path().join("explorer.exe.3208.dmp"));
        let got = crash_dumps_in(d.path());
        assert_eq!(got.len(), 1);
        assert!(name_lower(&got[0]).starts_with("aoe2de"));
    }

    #[test]
    fn replays_by_age() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path().join("multi").join("a.aoe2record");
        touch(&r);
        touch(&d.path().join("save.aoe2spgame"));
        // Nothing is older than 30 days yet.
        assert!(old_replays_in(d.path(), 30, SystemTime::now()).is_empty());
        // Seen from 40 days in the future, the replay is old; the saved game never counts.
        let later = SystemTime::now() + Duration::from_secs(40 * 86_400);
        assert_eq!(old_replays_in(d.path(), 30, later), vec![r]);
    }
}
