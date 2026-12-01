//! Finding the game without Steamworks: Steam's registry key + libraryfolders.vdf
//! (appmanifest_813780.acf), then a manual folder saved in settings.

use crate::reg::{self, Hive};
use crate::{util, vdf};
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const APP_ID: u32 = 813780;
pub const EXE: &str = "AoE2DE_s.exe";
/// SteamID64 of account id 0; account id = steamid64 - this.
pub const STEAMID64_BASE: u64 = 76561197960265728;

#[derive(Clone, Debug)]
pub struct GameInstall {
    /// Folder that holds AoE2DE_s.exe.
    pub dir: PathBuf,
    /// %USERPROFILE%\Games\Age of Empires 2 DE\<steamid64> (the most recently used one).
    pub profile_dir: Option<PathBuf>,
    pub steam_id: Option<String>,
    /// File version of AoE2DE_s.exe, e.g. "101.103.57257.0". Effect backups key on it.
    pub build: String,
    /// Steam install folder, for localconfig.vdf (launch options) and starting the game.
    pub steam_dir: Option<PathBuf>,
    /// Where this copy came from. Decides how Play starts it.
    pub source: Source,
}

/// Which store the install belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Steam,
    /// Xbox app / Microsoft Store (PC Game Pass) install.
    Xbox,
    /// A folder the user linked by hand.
    Manual,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self { Source::Steam => "Steam", Source::Xbox => "Xbox / Microsoft Store", Source::Manual => "Linked folder" }
    }
}

/// Package family of AoE2:DE on the Microsoft Store / Xbox app.
pub const STORE_FAMILY: &str = "Microsoft.MSPhoenix_8wekyb3d8bbwe";

impl GameInstall {
    pub fn exe(&self) -> PathBuf { self.dir.join(EXE) }

    /// Auto-detect. `manual` (from settings) wins when it contains the exe.
    pub fn detect(manual: Option<&std::path::Path>) -> anyhow::Result<GameInstall> {
        let steam = steam_dir();
        let (dir, source) = if let Some(m) = manual.filter(|m| m.join(EXE).is_file()) {
            (m.to_path_buf(), Source::Manual)
        } else if let Some(d) = steam.as_deref().and_then(|s| find_install(&library_folders(s))) {
            (d, Source::Steam)
        } else if let Some(d) = xbox_installs().into_iter().next() {
            (d, Source::Xbox)
        } else {
            bail!("Age of Empires II: DE was not found in Steam or the Xbox app. Link the game folder (the one with {EXE}) by hand.")
        };
        let (profile_dir, steam_id) = match profile_root().and_then(|r| find_profile(&r)) {
            Some((p, id)) => (Some(p), Some(id)),
            None => (None, None),
        };
        let dir = util::canonical(&dir);
        let build = file_version(&dir.join(EXE)).unwrap_or_else(|| "unknown".into());
        // A linked folder inside a Steam library still launches through Steam.
        let source = match source {
            Source::Manual if dir.to_string_lossy().to_ascii_lowercase().contains(r"steamapps\common") => Source::Steam,
            Source::Manual if dir.to_string_lossy().to_ascii_lowercase().contains("xboxgames") => Source::Xbox,
            s => s,
        };
        Ok(GameInstall { dir, profile_dir, steam_id, build, steam_dir: steam.map(|s| util::canonical(&s)), source })
    }

    /// Every install found on this PC, for the "choose install" list.
    pub fn candidates() -> Vec<(Source, PathBuf)> {
        let mut out = Vec::new();
        if let Some(d) = steam_dir().and_then(|s| find_install(&library_folders(&s))) {
            out.push((Source::Steam, d));
        }
        out.extend(xbox_installs().into_iter().map(|d| (Source::Xbox, d)));
        out
    }

    /// True while AoE2DE_s.exe is running (file tweaks are blocked then).
    pub fn is_running() -> bool { !find_processes(EXE).is_empty() }

    /// True while the game is being played (it has a window). A process stuck after closing
    /// does not count; see [`game_processes`].
    pub fn is_playing() -> bool { !game_processes().0.is_empty() }

    /// `<profile_dir>\profile`: Player.nfp, AdditionalOptions.aop, hotkey files.
    pub fn profile_files(&self) -> Option<PathBuf> { self.profile_dir.as_ref().map(|p| p.join("profile")) }

    /// `<profile_dir>\mods`.
    pub fn mods_dir(&self) -> Option<PathBuf> { self.profile_dir.as_ref().map(|p| p.join("mods")) }

    /// Steam account id (the userdata folder name), from the SteamID64.
    pub fn account_id(&self) -> Option<u32> {
        let id: u64 = self.steam_id.as_ref()?.parse().ok()?;
        id.checked_sub(STEAMID64_BASE).map(|a| a as u32)
    }

    /// Error if the game is running from this install (file changes are refused then).
    pub fn ensure_closed(&self) -> Result<()> {
        check_writable(&self.dir)
    }
}

/// Steam's folder from HKCU SteamPath, then HKLM InstallPath.
pub fn steam_dir() -> Option<PathBuf> {
    let candidates = [
        (Hive::CurrentUser, r"Software\Valve\Steam", "SteamPath"),
        (Hive::LocalMachine, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (Hive::LocalMachine, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ];
    candidates.iter().find_map(|(h, k, n)| {
        let s = reg::read_string(*h, k, n).ok()??;
        let p = PathBuf::from(s.replace('/', "\\"));
        p.is_dir().then_some(p)
    })
}

/// All Steam library folders (Steam's own folder first), from steamapps\libraryfolders.vdf.
pub fn library_folders(steam: &Path) -> Vec<PathBuf> {
    let mut out = vec![steam.to_path_buf()];
    let file = steam.join("steamapps").join("libraryfolders.vdf");
    if let Ok(text) = std::fs::read_to_string(&file) {
        for p in parse_library_folders(&text) {
            if !out.iter().any(|o| util::norm_path(o) == util::norm_path(&p)) {
                out.push(p);
            }
        }
    }
    out
}

/// Library paths in a libraryfolders.vdf (new `"0" { "path" ... }` and old `"1" "D:\\Lib"` forms).
pub fn parse_library_folders(text: &str) -> Vec<PathBuf> {
    let Ok(root) = vdf::parse(text) else { return Vec::new() };
    let Some(lf) = root.obj("libraryfolders") else { return Vec::new() };
    lf.0.iter()
        .filter(|(k, _)| k.chars().all(|c| c.is_ascii_digit()))
        .filter_map(|(_, v)| match v {
            vdf::Value::Obj(o) => o.str("path").map(PathBuf::from),
            vdf::Value::Str(s) => Some(PathBuf::from(s)),
        })
        .collect()
}

/// `installdir` from an appmanifest .acf.
pub fn parse_installdir(acf: &str) -> Option<String> {
    vdf::parse(acf).ok()?.obj("AppState")?.str("installdir").map(str::to_string)
}

/// The first library holding appmanifest_813780.acf whose installdir has the exe.
pub fn find_install(libraries: &[PathBuf]) -> Option<PathBuf> {
    libraries.iter().find_map(|lib| {
        let apps = lib.join("steamapps");
        let acf = std::fs::read_to_string(apps.join(format!("appmanifest_{APP_ID}.acf"))).ok()?;
        let dir = apps.join("common").join(parse_installdir(&acf)?);
        dir.join(EXE).is_file().then_some(dir)
    })
}

/// %USERPROFILE%\Games\Age of Empires 2 DE
pub fn profile_root() -> Option<PathBuf> {
    Some(dirs::home_dir()?.join("Games").join("Age of Empires 2 DE"))
}

/// Newest-used numeric subfolder (skipping "0"), and its name as the SteamID64.
pub fn find_profile(root: &Path) -> Option<(PathBuf, String)> {
    let mtime = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name != "0" && !name.is_empty() && name.chars().all(|c| c.is_ascii_digit())).then(|| (e.path(), name))
        })
        .max_by_key(|(p, _)| {
            // A folder's own mtime only changes when entries are added, so also look at the
            // files the game rewrites on every run.
            [p.clone(), p.join("profile"), p.join("profile").join("Player.nfp"), p.join("profile").join("AdditionalOptions.aop")]
                .iter()
                .map(|x| mtime(x))
                .max()
        })
}

/// "a.b.c.d" from the exe's VS_FIXEDFILEINFO.
pub fn file_version(path: &Path) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
    let w = util::wide_path(path);
    unsafe {
        let mut handle = 0u32;
        let size = GetFileVersionInfoSizeW(w.as_ptr(), &mut handle);
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(w.as_ptr(), 0, size, buf.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut info: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let root = util::wide("\\");
        if VerQueryValueW(buf.as_ptr().cast(), root.as_ptr(), &mut info, &mut len) == 0
            || info.is_null()
            || (len as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let fi = &*(info as *const VS_FIXEDFILEINFO);
        Some(format!(
            "{}.{}.{}.{}",
            fi.dwFileVersionMS >> 16,
            fi.dwFileVersionMS & 0xffff,
            fi.dwFileVersionLS >> 16,
            fi.dwFileVersionLS & 0xffff
        ))
    }
}

// ---- processes ------------------------------------------------------------------------------

/// PIDs of running processes with this exe name (case-insensitive). One Toolhelp snapshot.
pub fn find_processes(exe_name: &str) -> Vec<u32> {
    processes().into_iter().filter(|(_, n)| n.eq_ignore_ascii_case(exe_name)).map(|(p, _)| p).collect()
}

/// Every running process as (pid, exe name). One Toolhelp snapshot.
pub fn processes() -> Vec<(u32, String)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return out;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut pe);
        while ok != 0 {
            let end = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
            out.push((pe.th32ProcessID, String::from_utf16_lossy(&pe.szExeFile[..end])));
            ok = Process32NextW(snap, &mut pe);
        }
        CloseHandle(snap);
    }
    out
}

/// Full path of a process's exe (works for our own user's processes without admin).
pub fn process_image(pid: u32) -> Option<PathBuf> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        (ok != 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

pub fn is_steam_running() -> bool {
    !find_processes("steam.exe").is_empty()
}

/// Refuse writing `path` while the game could be using it: anything inside the folder of a
/// running AoE2DE_s.exe, or inside %USERPROFILE%\Games\Age of Empires 2 DE while any copy runs.
/// If a running copy's folder cannot be read, every write is refused.
pub fn check_writable(path: &Path) -> Result<()> {
    let pids = find_processes(EXE);
    if pids.is_empty() {
        return Ok(());
    }
    let msg = || anyhow::anyhow!("Age of Empires II is running. Close the game first, then try again.");
    if profile_root().is_some_and(|r| util::path_within(path, &r)) {
        return Err(msg());
    }
    let real_path = resolve_links(path);
    for pid in pids {
        match process_image(pid).and_then(|p| p.parent().map(Path::to_path_buf)) {
            Some(dir) if !util::path_within(path, &dir) && !util::path_within(&real_path, &resolve_links(&dir)) => {}
            _ => return Err(msg()),
        }
    }
    Ok(())
}

/// `path` with symlinks/junctions resolved (for the part that exists), so a game folder reached
/// through a link is still recognised.
fn resolve_links(path: &Path) -> PathBuf {
    let mut existing = path.to_path_buf();
    let mut rest = Vec::new();
    loop {
        if let Ok(c) = std::fs::canonicalize(&existing) {
            let mut out = c;
            for r in rest.iter().rev() {
                out.push(r);
            }
            return out;
        }
        match (existing.file_name().map(|n| n.to_os_string()), existing.parent()) {
            (Some(n), Some(p)) => {
                rest.push(n);
                existing = p.to_path_buf();
            }
            _ => return path.to_path_buf(),
        }
    }
}


/// Xbox app / Microsoft Store installs of AoE2:DE (folders that contain the exe).
///
/// Looked up three ways: the package's `PackageRootFolder` in the AppModel repository, the
/// `.GamingRoot` file the Xbox app writes at the root of each drive it installs to (it names the
/// library folder, `XboxGames` by default), and the older `ModifiableWindowsApps` location.
pub fn xbox_installs() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let repo = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    for name in reg::subkeys(Hive::CurrentUser, repo).unwrap_or_default() {
        if name.starts_with("Microsoft.MSPhoenix_") {
            if let Ok(Some(p)) = reg::read_string(Hive::CurrentUser, &format!(r"{repo}\{name}"), "PackageRootFolder") {
                roots.push(PathBuf::from(p));
            }
        }
    }
    for letter in b'A'..=b'Z' {
        let drive = PathBuf::from(format!("{}:\\", letter as char));
        let lib = std::fs::read(drive.join(".GamingRoot")).ok().and_then(|b| parse_gaming_root(&b)).unwrap_or_else(|| "XboxGames".into());
        for base in [drive.join(&lib), drive.join(r"Program Files\ModifiableWindowsApps")] {
            let Ok(rd) = std::fs::read_dir(&base) else { continue };
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                if n.contains("age of empires ii") || n.contains("age of empires 2") {
                    roots.push(e.path());
                }
            }
        }
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for r in roots {
        for d in [r.join("Content"), r.clone()] {
            if d.join(EXE).is_file() && !out.iter().any(|o| o == &d) {
                out.push(d);
            }
        }
    }
    out
}

/// `.GamingRoot`: "RGBX", a u32 count, then UTF-16 NUL-terminated folder names relative to the
/// drive root. Returns the first name.
pub fn parse_gaming_root(b: &[u8]) -> Option<String> {
    if b.len() < 10 || &b[..4] != b"RGBX" {
        return None;
    }
    let units: Vec<u16> = b[8..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
    let s = String::from_utf16(&units).ok()?;
    let s = s.trim_start_matches(['\\', '/']).to_string();
    (!s.is_empty()).then_some(s)
}

// ---- Playing, or stuck after closing --------------------------------------------------------------

/// How long a game process may run without a window before it counts as stuck. The game
/// opens its window within seconds of starting.
pub const STUCK_AFTER_SECS: u64 = 90;

/// Process ids that own a visible top-level window.
fn pids_with_windows() -> std::collections::HashSet<u32> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let set = &mut *(l as *mut std::collections::HashSet<u32>);
        if IsWindowVisible(h) != 0 {
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            set.insert(pid);
        }
        1
    }
    let mut set = std::collections::HashSet::new();
    // SAFETY: the callback only runs during EnumWindows and gets a pointer to `set`.
    unsafe { EnumWindows(Some(each), &mut set as *mut _ as LPARAM) };
    set
}

/// Seconds since the process started (None if it cannot be read).
fn process_age_secs(pid: u32) -> Option<u64> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
    use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let ft = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let z: FILETIME = std::mem::zeroed();
        let (mut c, mut e, mut k, mut u) = (z, z, z, z);
        let ok = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        let mut now: FILETIME = std::mem::zeroed();
        GetSystemTimeAsFileTime(&mut now);
        Some(ft(now).saturating_sub(ft(c)) / 10_000_000)
    }
}

/// The game's processes, split into the ones being played (they have a window, or have just
/// started) and the ones stuck after closing: no window for longer than [`STUCK_AFTER_SECS`].
/// A stuck one blocks Steam from starting the game again.
pub fn game_processes() -> (Vec<u32>, Vec<u32>) {
    let pids = find_processes(EXE);
    if pids.is_empty() {
        return (vec![], vec![]);
    }
    let windows = pids_with_windows();
    pids.into_iter().partition(|p| windows.contains(p) || process_age_secs(*p).is_none_or(|a| a < STUCK_AFTER_SECS))
}

/// Ends a game process that is stuck after closing. Refuses one that has a window again
/// (being played) or belongs to another user.
pub fn end_stuck(pid: u32) -> Result<()> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{TerminateProcess, PROCESS_TERMINATE};
    let (_, stuck) = game_processes();
    if !stuck.contains(&pid) {
        anyhow::bail!("The game is no longer stuck, so it was left alone.");
    }
    let me = crate::watcher::own_user().ok_or_else(|| anyhow::anyhow!("could not read your user account"))?;
    let h = crate::watcher::open_own(pid, PROCESS_TERMINATE, &me).ok_or_else(|| anyhow::anyhow!("Windows did not allow ending the game process"))?;
    // SAFETY: valid handle from open_own.
    let ok = unsafe { TerminateProcess(h, 1) };
    unsafe { CloseHandle(h) };
    if ok == 0 {
        anyhow::bail!("Windows did not allow ending the game process");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn gaming_root_file() {
        let mut b = b"RGBX\x01\x00\x00\x00".to_vec();
        for u in r"\XboxGames".encode_utf16() { b.extend_from_slice(&u.to_le_bytes()); }
        b.extend_from_slice(&[0, 0]);
        assert_eq!(parse_gaming_root(&b).as_deref(), Some("XboxGames"));
        assert_eq!(parse_gaming_root(b"nope"), None);
    }

    use super::*;

    #[test]
    fn library_folders_new_and_old_format() {
        let new = "\"libraryfolders\"\n{\n\t\"contentstatsid\"\t\t\"1\"\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"E:\\\\Games\\\\Steam Library\"\n\t}\n}\n";
        assert_eq!(parse_library_folders(new), vec![PathBuf::from(r"C:\Steam"), PathBuf::from(r"E:\Games\Steam Library")]);
        let old = "\"LibraryFolders\"\n{\n\t\"TimeNextStatsReport\"\t\t\"1\"\n\t\"1\"\t\t\"D:\\\\SteamLibrary\"\n}\n";
        assert_eq!(parse_library_folders(old), vec![PathBuf::from(r"D:\SteamLibrary")]);
    }

    #[test]
    fn finds_install_and_profile() {
        let d = tempfile::tempdir().unwrap();
        let lib1 = d.path().join("lib1");
        let lib2 = d.path().join("lib2");
        std::fs::create_dir_all(lib1.join("steamapps")).unwrap();
        let game = lib2.join("steamapps").join("common").join("AoE2DE");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join(EXE), b"MZ").unwrap();
        std::fs::write(
            lib2.join("steamapps").join("appmanifest_813780.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"813780\"\n\t\"installdir\"\t\t\"AoE2DE\"\n}\n",
        )
        .unwrap();
        assert_eq!(find_install(&[lib1, lib2]), Some(game));

        let root = d.path().join("profiles");
        for n in ["0", "76561198000000001", "76561198000000002", "notes"] {
            std::fs::create_dir_all(root.join(n).join("profile")).unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(root.join("76561198000000001").join("profile").join("Player.nfp"), b"x").unwrap();
        let (p, id) = find_profile(&root).unwrap();
        assert_eq!(id, "76561198000000001");
        assert_eq!(p, root.join("76561198000000001"));
    }

    #[test]
    fn detect_this_pc() {
        // Read-only. Only checks consistency when the game is installed here.
        if let Ok(g) = GameInstall::detect(None) {
            eprintln!("{g:?} running={}", GameInstall::is_running());
            assert!(g.exe().is_file());
            assert_ne!(g.build, "unknown");
            if GameInstall::is_running() {
                assert!(g.ensure_closed().is_err());
                assert!(check_writable(&g.dir.join("resources").join("x.json")).is_err());
                assert!(check_writable(&resolve_links(&g.dir).join("x.json")).is_err());
                assert!(check_writable(&std::env::temp_dir().join("x.json")).is_ok());
            }
        }
    }

    #[test]
    fn account_id_from_steamid() {
        let g = GameInstall { dir: PathBuf::new(), profile_dir: None, steam_id: Some("76561198286982586".into()), build: String::new(), steam_dir: None, source: crate::game::Source::Manual };
        assert_eq!(g.account_id(), Some(326716858));
    }

    #[test]
    fn own_exe_has_a_version_or_none() {
        // kernel32.dll always has version info.
        let v = file_version(Path::new(r"C:\Windows\System32\kernel32.dll")).unwrap();
        assert_eq!(v.split('.').count(), 4);
    }
}
