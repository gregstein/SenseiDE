//! Faster game start: read the files AoE2 loads before its main menu, front to back, so
//! Windows keeps them in memory and the game finds them there.
//!
//! On a hard drive the game's own start is slow because it reads thousands of files and pieces
//! of its sound banks in a scattered order: a hard drive manages 1-2 MB/s that way, but well over
//! 100 MB/s reading whole files in order. Reading the same files in order first turns a cold start
//! into a warm one. Nothing is written or changed; Windows simply has the files cached.

use crate::GameInstall;
use anyhow::Result;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

/// Folders (relative to the game folder) read before the main menu: (folder, recursive, file
/// pattern). `{lang}` is the voice language folder, `{text}` the text language folder.
const SET: &[(&str, bool, &str)] = &[
    ("", false, "*.exe"),
    ("", false, "*.dll"),
    ("", false, "*.dat"),
    ("wwise", false, "*.pck"),
    ("wwise\\{lang}", true, "*"),
    ("resources\\_common\\dat", true, "*"),
    ("resources\\_common\\wpfg", true, "*"),
    ("resources\\_common\\fonts", true, "*"),
    ("resources\\_common\\particles", true, "*"),
    ("resources\\_common\\drs", false, "*.txt"),
    ("resources\\_common\\drs\\interface", true, "*"),
    ("resources\\_common\\drs\\gamedata_x2", true, "*"),
    ("resources\\_common\\shaders", true, "*"),
    ("resources\\_common\\palettes", true, "*"),
    ("resources\\_common\\cursors", true, "*"),
    ("resources\\_common\\campaign", false, "*"),
    ("resources\\_common\\xs", true, "*"),
    ("resources\\_common\\strings", true, "*"),
    ("resources\\_common\\ai", true, "*"),
    ("resources\\_common\\achievements", true, "*"),
    ("resources\\{text}\\strings", true, "*"),
    ("widgetui", false, "*"),
    ("widgetui\\templates", true, "*"),
    ("widgetui\\textures\\atlas\\UHD", true, "*"),
    ("widgetui\\textures\\campaign\\campaign_selection", true, "*"),
    ("widgetui\\textures\\menu", true, "*"),
    ("widgetui\\textures\\backgrounds", true, "*"),
    ("widgetui\\textures\\ingame\\panels", true, "*"),
    ("widgetui\\textures\\gamemode", false, "*"),
    ("BattleServer", false, "*"),
];

/// Voice languages that have their own sound banks; others use English voices.
const VOICE_LANGS: &[&str] = &["br", "de", "en", "es", "fr", "it", "ko", "mx", "zh"];

/// Below this much RAM the cached files would only push out what the game needs.
const MIN_RAM: u64 = 7 << 30; // "8 GB" PCs report a little under 8 GiB

/// Live progress of [`warm`], for a progress bar: bytes read so far out of the total.
#[derive(Debug, Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
}

impl Progress {
    /// 0.0 to 1.0 (0 before the total is known).
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            return 0.0;
        }
        (self.done.load(Ordering::Relaxed) as f32 / total as f32).min(1.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub files: usize,
    pub bytes: u64,
    pub secs: f32,
}

impl Report {
    /// Read speed: high means the files were already in memory.
    pub fn mb_per_sec(&self) -> f32 {
        self.bytes as f32 / 1e6 / self.secs.max(0.01)
    }
}

fn matches(name: &str, pat: &str) -> bool {
    match pat.strip_prefix('*') {
        Some("") => true,
        Some(ext) => name.to_ascii_lowercase().ends_with(&ext.to_ascii_lowercase()),
        None => name.eq_ignore_ascii_case(pat),
    }
}

fn walk(dir: &Path, recursive: bool, pat: &str, out: &mut Vec<(PathBuf, u64)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            if recursive {
                walk(&e.path(), true, pat, out);
            }
        } else if matches(&e.file_name().to_string_lossy(), pat) {
            if let Ok(m) = e.metadata() {
                out.push((e.path(), m.len()));
            }
        }
    }
}

/// The files the game reads before its main menu, sorted by path (close to their order on disk).
pub fn startup_files(game: &GameInstall) -> Vec<(PathBuf, u64)> {
    let text = crate::gamebench::game_language(game);
    let voice = if VOICE_LANGS.contains(&text) { text } else { "en" };
    let mut out = Vec::new();
    for (rel, rec, pat) in SET {
        let rel = rel.replace("{lang}", voice).replace("{text}", text);
        walk(&game.dir.join(rel), *rec, pat, &mut out);
    }
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// Total size of [`startup_files`].
pub fn startup_bytes(game: &GameInstall) -> u64 {
    startup_files(game).iter().map(|f| f.1).sum()
}

/// Whether the game folder (following links, such as a Steam folder linked to another drive)
/// is on a drive that has to seek: a hard drive. `None` when Windows does not say.
pub fn on_hard_drive(game: &GameInstall) -> Option<bool> {
    let real = std::fs::canonicalize(&game.dir).ok()?;
    let s = real.to_string_lossy();
    // \\?\D:\Games\AoE2DE -> D:
    let letter = s.trim_start_matches(r"\\?\").chars().next().filter(|c| c.is_ascii_alphabetic())?;
    seek_penalty(letter)
}

#[cfg(windows)]
fn seek_penalty(letter: char) -> Option<bool> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::Ioctl::{
        PropertyStandardQuery, StorageDeviceSeekPenaltyProperty, DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY,
        STORAGE_PROPERTY_QUERY,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    let path = crate::util::wide(&format!(r"\\.\{letter}:"));
    // No access rights needed for this query, so no administrator rights either.
    let h = unsafe { CreateFileW(path.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
    if h == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut q: STORAGE_PROPERTY_QUERY = unsafe { std::mem::zeroed() };
    q.PropertyId = StorageDeviceSeekPenaltyProperty;
    q.QueryType = PropertyStandardQuery;
    let mut d: DEVICE_SEEK_PENALTY_DESCRIPTOR = unsafe { std::mem::zeroed() };
    let mut got = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            &q as *const _ as *const _,
            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            &mut d as *mut _ as *mut _,
            std::mem::size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
            &mut got,
            std::ptr::null_mut(),
        )
    } != 0;
    unsafe { CloseHandle(h) };
    (ok && got as usize >= std::mem::size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>()).then_some(d.IncursSeekPenalty != 0)
}

#[cfg(not(windows))]
fn seek_penalty(_letter: char) -> Option<bool> {
    None
}

/// (installed, available) memory in bytes. Available counts cached files too: Windows hands
/// that memory to programs whenever they need it.
fn memory() -> (u64, u64) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) != 0 {
            return (m.ullTotalPhys, m.ullAvailPhys);
        }
    }
    (u64::MAX, u64::MAX)
}

/// Why the preload would not help or would not fit, if so.
pub fn skip_reason(game: &GameInstall) -> Option<String> {
    if on_hard_drive(game) == Some(false) {
        return Some("The game is on an SSD, which already starts it quickly.".into());
    }
    let (total, free) = memory();
    if total < MIN_RAM {
        return Some("This PC has less than 8 GB of memory: keeping the game's files cached would leave too little for the game.".into());
    }
    let need = startup_bytes(game);
    if free < need {
        return Some(format!("Not enough free memory right now ({:.1} GB free, the files take {:.1} GB). Close a few programs and try again.", free as f64 / 1e9, need as f64 / 1e9));
    }
    None
}

/// Lowers this thread's disk priority for a background preload, and puts it back on drop.
///
/// Windows' background mode also lowers memory priority, and files read at low memory priority
/// are the first memory Windows reuses: the game's own start would throw them away. So memory
/// priority goes back to normal and only the disk priority stays low. (Measured: with low memory
/// priority the preload saved 12%, with normal memory priority about half of the start.)
struct Background;

impl Background {
    fn begin() -> Background {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::Threading::{
                GetCurrentThread, SetThreadInformation, SetThreadPriority, ThreadMemoryPriority, MEMORY_PRIORITY_INFORMATION,
                MEMORY_PRIORITY_NORMAL, THREAD_MODE_BACKGROUND_BEGIN,
            };
            SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
            let mp = MEMORY_PRIORITY_INFORMATION { MemoryPriority: MEMORY_PRIORITY_NORMAL };
            SetThreadInformation(
                GetCurrentThread(),
                ThreadMemoryPriority,
                &mp as *const _ as *const _,
                std::mem::size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
            );
        }
        Background
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_END};
            SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END);
        }
    }
}

/// Reads the startup files front to back. `background` lowers the disk priority so the PC stays
/// responsive (use it when nothing waits on the result). Stops early when `cancel` is set.
/// `progress` follows along for a progress bar.
pub fn warm(game: &GameInstall, background: bool, cancel: &AtomicBool, progress: &Progress) -> Result<Report> {
    let _bg = background.then(Background::begin);
    let files = startup_files(game);
    progress.done.store(0, Ordering::Relaxed);
    progress.total.store(files.iter().map(|f| f.1).sum(), Ordering::Relaxed);
    let t0 = Instant::now();
    let mut buf = vec![0u8; 1 << 20];
    let mut report = Report::default();
    for (path, _) in &files {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(mut f) = std::fs::File::open(path) else { continue };
        use std::io::Read;
        loop {
            match f.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    report.bytes += n as u64;
                    progress.done.store(report.bytes, Ordering::Relaxed);
                }
            }
        }
        report.files += 1;
    }
    report.secs = t0.elapsed().as_secs_f32();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        assert!(matches("Base.pck", "*.pck"));
        assert!(matches("BASE.PCK", "*.pck"));
        assert!(!matches("Base.pck.bak", "*.pck"));
        assert!(matches("anything", "*"));
    }

    #[test]
    fn lists_the_startup_set() {
        let dir = tempfile::tempdir().unwrap();
        let mk = |rel: &str, len: usize| {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, vec![1u8; len]).unwrap();
        };
        mk("AoE2DE_s.exe", 10);
        mk("wwise\\Base.pck", 20);
        mk("wwise\\en\\Base.pck", 5);
        mk("wwise\\de\\Base.pck", 5); // other voice language: left out
        mk("resources\\_common\\drs\\graphics\\u_vil.smx", 99); // in-game sprites: left out
        mk("resources\\_common\\drs\\graphics_x2.txt", 1);
        let game = GameInstall { dir: dir.path().to_path_buf(), profile_dir: None, steam_id: None, build: "1".into(), steam_dir: None, source: crate::game::Source::Manual };
        let names: Vec<String> = startup_files(&game).iter().map(|f| f.0.strip_prefix(dir.path()).unwrap().display().to_string()).collect();
        assert_eq!(names, ["AoE2DE_s.exe", "resources\\_common\\drs\\graphics_x2.txt", "wwise\\Base.pck", "wwise\\en\\Base.pck"]);
        assert_eq!(startup_bytes(&game), 36);
        let p = Progress::default();
        assert_eq!(p.fraction(), 0.0);
        let r = warm(&game, true, &AtomicBool::new(false), &p).unwrap();
        assert_eq!((r.files, r.bytes), (4, 36));
        assert_eq!(p.fraction(), 1.0);
    }
}
