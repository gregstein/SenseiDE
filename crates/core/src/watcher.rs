//! "Game session" mode: a background thread that notices AoE2DE_s.exe starting (cheap Toolhelp
//! snapshot every 2 s), raises its priority and switches to a high-performance power scheme,
//! then puts the original scheme back when the game exits.
//!
//! Optional extras at game start: lower known background apps to Below normal, trim other
//! programs' working sets, and mute Windows notifications. Everything is put back on exit.
//!
//! If SenseiDE dies mid-session, `watcher-session.json` remembers the original power scheme and
//! notification setting, and the next `start` puts them back once the game is closed.

use crate::game::{self, EXE};
use crate::journal::RegData;
use crate::reg::{self, Hive};
use crate::settings::Settings;
use crate::util;
use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows_sys::core::GUID;

pub const POLL: Duration = Duration::from_secs(2);

// ---- power schemes ----------------------------------------------------------------------------

/// Hidden "Ultimate Performance" template (duplicated, never used directly).
pub const ULTIMATE_PERFORMANCE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
pub const HIGH_PERFORMANCE: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";

pub fn parse_guid(s: &str) -> Result<GUID> {
    let h: String = s.trim().trim_matches(|c| c == '{' || c == '}').chars().filter(|c| *c != '-').collect();
    if h.len() != 32 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("not a GUID: {s}");
    }
    let b = hex::decode(&h)?;
    Ok(GUID {
        data1: u32::from_be_bytes(b[0..4].try_into()?),
        data2: u16::from_be_bytes(b[4..6].try_into()?),
        data3: u16::from_be_bytes(b[6..8].try_into()?),
        data4: b[8..16].try_into()?,
    })
}

pub fn format_guid(g: &GUID) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{}",
        g.data1, g.data2, g.data3, g.data4[0], g.data4[1], hex::encode(&g.data4[2..])
    )
}

fn take_guid(p: *mut GUID) -> String {
    use windows_sys::Win32::Foundation::LocalFree;
    let s = format_guid(unsafe { &*p });
    unsafe { LocalFree(p.cast()) };
    s
}

pub fn active_scheme() -> Result<String> {
    use windows_sys::Win32::System::Power::PowerGetActiveScheme;
    let mut p: *mut GUID = std::ptr::null_mut();
    let rc = unsafe { PowerGetActiveScheme(std::ptr::null_mut(), &mut p) };
    if rc != 0 || p.is_null() {
        bail!("could not read the active power plan (error {rc})");
    }
    Ok(take_guid(p))
}

pub fn set_active_scheme(guid: &str) -> Result<()> {
    use windows_sys::Win32::System::Power::PowerSetActiveScheme;
    let g = parse_guid(guid)?;
    let rc = unsafe { PowerSetActiveScheme(std::ptr::null_mut(), &g) };
    if rc != 0 {
        bail!("could not switch power plan to {guid} (error {rc})");
    }
    Ok(())
}

/// The scheme's display name; `None` when it does not exist.
pub fn scheme_name(guid: &str) -> Option<String> {
    use windows_sys::Win32::System::Power::PowerReadFriendlyName;
    let g = parse_guid(guid).ok()?;
    let mut size = 0u32;
    let rc = unsafe { PowerReadFriendlyName(std::ptr::null_mut(), &g, std::ptr::null(), std::ptr::null(), std::ptr::null_mut(), &mut size) };
    if rc != 0 || size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let rc = unsafe { PowerReadFriendlyName(std::ptr::null_mut(), &g, std::ptr::null(), std::ptr::null(), buf.as_mut_ptr(), &mut size) };
    if rc != 0 {
        return None;
    }
    let w: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    Some(String::from_utf16_lossy(&w))
}

pub fn scheme_exists(guid: &str) -> bool {
    scheme_name(guid).is_some()
}

pub fn duplicate_scheme(source: &str) -> Result<String> {
    use windows_sys::Win32::System::Power::PowerDuplicateScheme;
    let g = parse_guid(source)?;
    let mut p: *mut GUID = std::ptr::null_mut();
    let rc = unsafe { PowerDuplicateScheme(std::ptr::null_mut(), &g, &mut p) };
    if rc != 0 || p.is_null() {
        bail!("could not create a power plan from {source} (error {rc})");
    }
    Ok(take_guid(p))
}

pub fn delete_scheme(guid: &str) -> Result<()> {
    use windows_sys::Win32::System::Power::PowerDeleteScheme;
    let g = parse_guid(guid)?;
    let rc = unsafe { PowerDeleteScheme(std::ptr::null_mut(), &g) };
    if rc != 0 {
        bail!("could not delete power plan {guid} (error {rc})");
    }
    Ok(())
}

/// A high-performance scheme to use while playing: `existing` if it still exists, else a fresh
/// copy of Ultimate Performance, else High Performance (or a copy of it).
/// Returns (guid, created_by_us).
pub fn ensure_perf_scheme(existing: Option<&str>) -> Result<(String, bool)> {
    if let Some(g) = existing.filter(|g| scheme_exists(g)) {
        return Ok((g.to_string(), false));
    }
    if let Ok(g) = duplicate_scheme(ULTIMATE_PERFORMANCE) {
        return Ok((g, true));
    }
    if scheme_exists(HIGH_PERFORMANCE) {
        return Ok((HIGH_PERFORMANCE.to_string(), false));
    }
    duplicate_scheme(HIGH_PERFORMANCE).map(|g| (g, true)).map_err(|e| anyhow!("no high-performance power plan available: {e:#}"))
}

// ---- process priority ---------------------------------------------------------------------------

/// Raise a process to High priority (never lowers Realtime/High). Returns true if changed.
pub fn raise_priority(pid: u32) -> Result<bool> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::*;
    unsafe {
        let h = OpenProcess(PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            bail!("could not open process {pid}");
        }
        let cur = GetPriorityClass(h);
        let changed = if cur == HIGH_PRIORITY_CLASS || cur == REALTIME_PRIORITY_CLASS {
            false
        } else {
            SetPriorityClass(h, HIGH_PRIORITY_CLASS) != 0
        };
        CloseHandle(h);
        Ok(changed)
    }
}

// ---- background apps, RAM, notifications ---------------------------------------------------------

/// Background programs the "calm" option lowers to Below normal while the game runs
/// (lowercase exe names; `leagueclient*` matches by prefix).
pub const BACKGROUND_APPS: &[&str] = &[
    "chrome.exe", "msedge.exe", "firefox.exe", "opera.exe", "brave.exe", "onedrive.exe", "teams.exe", "ms-teams.exe",
    "spotify.exe", "steamwebhelper.exe", "epicgameslauncher.exe", "eadesktop.exe", "battle.net.exe", "riotclientservices.exe",
    "dropbox.exe", "googledrivefs.exe", "adobecollabsync.exe",
];

pub fn is_background_app(exe: &str) -> bool {
    let e = exe.to_ascii_lowercase();
    BACKGROUND_APPS.contains(&e.as_str()) || (e.starts_with("leagueclient") && e.ends_with(".exe"))
}

/// Priority classes from lowest to highest; unknown classes rank as Normal.
fn priority_rank(class: u32) -> u8 {
    use windows_sys::Win32::System::Threading::*;
    match class {
        IDLE_PRIORITY_CLASS => 0,
        BELOW_NORMAL_PRIORITY_CLASS => 1,
        ABOVE_NORMAL_PRIORITY_CLASS => 3,
        HIGH_PRIORITY_CLASS => 4,
        REALTIME_PRIORITY_CLASS => 5,
        _ => 2,
    }
}

/// A process the watcher lowered, and its class before.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lowered {
    pub pid: u32,
    pub name: String,
    pub original_class: u32,
}

/// Which running processes to lower: known background apps, never the game or SenseiDE.
pub fn calm_candidates(running: &[(u32, String)], skip: &[u32]) -> Vec<(u32, String)> {
    running.iter().filter(|(p, n)| !skip.contains(p) && is_background_app(n)).cloned().collect()
}

/// Which lowered processes to put back: only pids still running under the same exe name
/// (a pid reused by another program is left alone).
pub fn restore_candidates<'a>(lowered: &'a [Lowered], running: &[(u32, String)]) -> Vec<&'a Lowered> {
    lowered.iter().filter(|l| running.iter().any(|(p, n)| *p == l.pid && n.eq_ignore_ascii_case(&l.name))).collect()
}

/// The SID bytes of a process's user (None if it cannot be read).
fn process_user(h: windows_sys::Win32::Foundation::HANDLE) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{GetLengthSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows_sys::Win32::System::Threading::OpenProcessToken;
    unsafe {
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(h, TOKEN_QUERY, &mut tok) == 0 {
            return None;
        }
        // u64 storage keeps TOKEN_USER suitably aligned.
        let mut buf = vec![0u64; 64];
        let mut len = 0u32;
        let ok = GetTokenInformation(tok, TokenUser, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, &mut len);
        CloseHandle(tok);
        if ok == 0 {
            return None;
        }
        let tu = &*(buf.as_ptr() as *const TOKEN_USER);
        let sid = tu.User.Sid;
        let n = GetLengthSid(sid) as usize;
        Some(std::slice::from_raw_parts(sid as *const u8, n).to_vec())
    }
}

pub(crate) fn own_user() -> Option<Vec<u8>> {
    process_user(unsafe { windows_sys::Win32::System::Threading::GetCurrentProcess() })
}

/// Open a process of the current user with `access` (+ query rights). None for other users'
/// or protected processes.
pub(crate) fn open_own(pid: u32, access: u32, me: &[u8]) -> Option<windows_sys::Win32::Foundation::HANDLE> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let h = OpenProcess(access | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        if process_user(h).as_deref() != Some(me) {
            CloseHandle(h);
            return None;
        }
        Some(h)
    }
}

/// Lower known background apps of this user to Below normal. Returns what was changed.
pub fn calm_background(skip: &[u32]) -> Vec<Lowered> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::*;
    let Some(me) = own_user() else { return Vec::new() };
    let mut out = Vec::new();
    for (pid, name) in calm_candidates(&game::processes(), skip) {
        let Some(h) = open_own(pid, PROCESS_SET_INFORMATION, &me) else { continue };
        unsafe {
            let cur = GetPriorityClass(h);
            if cur != 0 && priority_rank(cur) > priority_rank(BELOW_NORMAL_PRIORITY_CLASS) && SetPriorityClass(h, BELOW_NORMAL_PRIORITY_CLASS) != 0 {
                out.push(Lowered { pid, name, original_class: cur });
            }
            CloseHandle(h);
        }
    }
    out
}

/// Put lowered processes back (only those still Below normal, so a change the user made
/// meanwhile is kept). Returns how many were restored.
pub fn restore_background(lowered: &[Lowered]) -> usize {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::*;
    let Some(me) = own_user() else { return 0 };
    let running = game::processes();
    let mut n = 0;
    for l in restore_candidates(lowered, &running) {
        let Some(h) = open_own(l.pid, PROCESS_SET_INFORMATION, &me) else { continue };
        unsafe {
            if GetPriorityClass(h) == BELOW_NORMAL_PRIORITY_CLASS && SetPriorityClass(h, l.original_class) != 0 {
                n += 1;
            }
            CloseHandle(h);
        }
    }
    n
}

/// Trim the working sets of this user's other processes (Windows pages the memory back in
/// as needed). Errors are ignored. Returns megabytes released.
pub fn free_ram(skip: &[u32]) -> u64 {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::ProcessStatus::{K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::PROCESS_SET_QUOTA;
    let Some(me) = own_user() else { return 0 };
    let ws = |h: HANDLE| unsafe {
        let mut c: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        (K32GetProcessMemoryInfo(h, &mut c, c.cb) != 0).then_some(c.WorkingSetSize as u64)
    };
    let mut freed = 0u64;
    for (pid, _) in game::processes() {
        if pid <= 4 || skip.contains(&pid) {
            continue;
        }
        let Some(h) = open_own(pid, PROCESS_SET_QUOTA, &me) else { continue };
        let before = ws(h);
        let ok = unsafe { K32EmptyWorkingSet(h) } != 0;
        let after = ws(h);
        unsafe { CloseHandle(h) };
        if let (true, Some(b), Some(a)) = (ok, before, after) {
            freed += b.saturating_sub(a);
        }
    }
    freed / (1024 * 1024)
}

pub const TOAST_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\PushNotifications";
pub const TOAST_VALUE: &str = "ToastEnabled";

// ---- the watcher -----------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct WatchConfig {
    pub high_priority: bool,
    pub power_plan: bool,
    pub perf_scheme: Option<String>,
    pub calm_background: bool,
    pub free_ram: bool,
    pub quiet_notifications: bool,
    /// Where watcher-session.json lives (SenseiDE's app folder).
    pub state_dir: PathBuf,
}

impl From<&Settings> for WatchConfig {
    fn from(s: &Settings) -> Self {
        WatchConfig {
            high_priority: s.high_priority_while_playing,
            power_plan: s.power_plan_while_playing,
            perf_scheme: s.perf_scheme.clone(),
            calm_background: s.calm_background_while_playing,
            free_ram: s.free_ram_on_start,
            quiet_notifications: s.quiet_notifications_while_playing,
            state_dir: if s.root.as_os_str().is_empty() { util::app_dir().unwrap_or_default() } else { s.root.clone() },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum WatchEvent {
    GameStarted { pid: u32 },
    PriorityRaised { pid: u32 },
    PowerPlanSwitched { from: String, to: String },
    PowerPlanRestored { to: String },
    /// Background apps lowered to Below normal.
    BackgroundCalmed { count: usize },
    BackgroundRestored { count: usize },
    /// Working sets trimmed at game start.
    RamFreed { mb: u64 },
    NotificationsMuted,
    NotificationsRestored,
    GameExited { pid: u32 },
    Error(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WatchStatus {
    pub game_pid: Option<u32>,
    pub priority_raised: bool,
    /// Original scheme while the high-performance one is active.
    pub power_switched_from: Option<String>,
    /// Background apps currently lowered.
    pub calmed: usize,
    /// MB released at the last game start.
    pub freed_mb: Option<u64>,
    pub notifications_muted: bool,
    pub last_error: Option<String>,
}

enum Ctl {
    Update(WatchConfig),
    Stop,
}

pub struct WatcherHandle {
    events: Receiver<WatchEvent>,
    ctl: Sender<Ctl>,
    status: Arc<Mutex<WatchStatus>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl WatcherHandle {
    /// Everything that happened since the last call (non-blocking).
    pub fn events(&self) -> Vec<WatchEvent> {
        self.events.try_iter().collect()
    }
    pub fn status(&self) -> WatchStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
    /// Apply changed settings (call after any "while playing" tweak is applied or reverted).
    pub fn update(&self, settings: &Settings) {
        let _ = self.ctl.send(Ctl::Update(WatchConfig::from(settings)));
    }
    /// Stop the thread; puts back everything it changed.
    pub fn stop(mut self) {
        self.shutdown();
    }
    fn shutdown(&mut self) {
        let _ = self.ctl.send(Ctl::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for WatcherHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub fn start(settings: &Settings) -> WatcherHandle {
    start_with(WatchConfig::from(settings))
}

pub fn start_with(cfg: WatchConfig) -> WatcherHandle {
    let (ev_tx, ev_rx) = mpsc::channel();
    let (ctl_tx, ctl_rx) = mpsc::channel();
    let status = Arc::new(Mutex::new(WatchStatus::default()));
    let st = status.clone();
    let thread = std::thread::Builder::new()
        .name("sensei-watcher".into())
        .spawn(move || Session::new(cfg, ev_tx, st).run(ctl_rx))
        .ok();
    WatcherHandle { events: ev_rx, ctl: ctl_tx, status, thread }
}

/// What must be put back if SenseiDE stops mid-game (watcher-session.json).
/// Older files only had `original` + `perf`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionFile {
    /// Power scheme before the switch, and the one switched to.
    pub original: Option<String>,
    pub perf: Option<String>,
    /// Set while notifications are muted.
    pub toast: Option<ToastSaved>,
}

/// ToastEnabled before muting (`None` = the value did not exist).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ToastSaved {
    pub original: Option<RegData>,
}

impl SessionFile {
    pub fn is_empty(&self) -> bool {
        self.original.is_none() && self.toast.is_none()
    }
    pub fn load(path: &std::path::Path) -> Option<SessionFile> {
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }
    /// Write it, or delete the file when there is nothing to put back.
    pub fn store(&self, path: &std::path::Path) -> Result<()> {
        if self.is_empty() {
            let _ = std::fs::remove_file(path);
            Ok(())
        } else {
            util::write_atomic(path, &serde_json::to_vec(self)?)
        }
    }
}

struct Session {
    cfg: WatchConfig,
    events: Sender<WatchEvent>,
    status: Arc<Mutex<WatchStatus>>,
    pid: Option<u32>,
    saved: SessionFile,
    lowered: Vec<Lowered>,
}

impl Session {
    fn new(cfg: WatchConfig, events: Sender<WatchEvent>, status: Arc<Mutex<WatchStatus>>) -> Session {
        Session { cfg, events, status, pid: None, saved: SessionFile::default(), lowered: Vec::new() }
    }

    fn session_file(&self) -> PathBuf {
        self.cfg.state_dir.join("watcher-session.json")
    }

    fn persist(&self) {
        if let Err(e) = self.saved.store(&self.session_file()) {
            self.emit(WatchEvent::Error(format!("{e:#}")));
        }
    }

    fn emit(&self, e: WatchEvent) {
        if let (WatchEvent::Error(msg), Ok(mut s)) = (&e, self.status.lock()) {
            s.last_error = Some(msg.clone());
        }
        let _ = self.events.send(e);
    }

    fn err(&self, e: anyhow::Error) {
        self.emit(WatchEvent::Error(format!("{e:#}")));
    }

    fn publish(&self) {
        if let Ok(mut s) = self.status.lock() {
            s.game_pid = self.pid;
            s.power_switched_from = self.saved.original.clone();
            s.calmed = self.lowered.len();
            s.notifications_muted = self.saved.toast.is_some();
            if self.pid.is_none() {
                s.priority_raised = false;
            }
        }
    }

    fn run(mut self, ctl: Receiver<Ctl>) {
        self.recover_crashed_session();
        loop {
            self.tick();
            self.publish();
            match ctl.recv_timeout(POLL) {
                Ok(Ctl::Update(c)) => {
                    self.cfg = c;
                    if !self.cfg.power_plan {
                        self.restore_power();
                    }
                    if !self.cfg.calm_background {
                        self.restore_calm();
                    }
                    if !self.cfg.quiet_notifications {
                        self.restore_toast();
                    }
                }
                Ok(Ctl::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        self.end_session();
        self.publish();
    }

    fn recover_crashed_session(&mut self) {
        let Some(f) = SessionFile::load(&self.session_file()) else { return };
        self.saved = f;
        if game::find_processes(EXE).is_empty() {
            // The game is closed: put everything back now.
            self.restore_power();
            self.restore_toast();
        }
        // Otherwise adopt it; it is restored when the game exits.
    }

    fn tick(&mut self) {
        // A game process stuck after closing (no window) ends the session like a real exit.
        let pids = game::game_processes().0;
        if let Some(p) = self.pid {
            if !pids.contains(&p) {
                self.pid = None;
                self.end_session();
                self.emit(WatchEvent::GameExited { pid: p });
            }
        }
        if self.pid.is_none() {
            if let Some(&p) = pids.first() {
                self.pid = Some(p);
                self.emit(WatchEvent::GameStarted { pid: p });
                self.on_game_start(p);
            }
        }
    }

    fn end_session(&mut self) {
        self.restore_power();
        self.restore_toast();
        self.restore_calm();
    }

    fn on_game_start(&mut self, pid: u32) {
        if self.cfg.high_priority {
            match raise_priority(pid) {
                Ok(_) => {
                    if let Ok(mut s) = self.status.lock() {
                        s.priority_raised = true;
                    }
                    self.emit(WatchEvent::PriorityRaised { pid });
                }
                Err(e) => self.err(e),
            }
        }
        if self.cfg.power_plan && self.saved.original.is_none() {
            if let Err(e) = self.switch_power() {
                self.err(e);
            }
        }
        if self.cfg.quiet_notifications && self.saved.toast.is_none() {
            if let Err(e) = self.mute_toast() {
                self.err(e);
            }
        }
        let skip = [pid, std::process::id()];
        if self.cfg.calm_background && self.lowered.is_empty() {
            self.lowered = calm_background(&skip);
            self.emit(WatchEvent::BackgroundCalmed { count: self.lowered.len() });
        }
        if self.cfg.free_ram {
            let mb = free_ram(&skip);
            if let Ok(mut s) = self.status.lock() {
                s.freed_mb = Some(mb);
            }
            self.emit(WatchEvent::RamFreed { mb });
        }
    }

    fn switch_power(&mut self) -> Result<()> {
        let (perf, _) = ensure_perf_scheme(self.cfg.perf_scheme.as_deref())?;
        let original = active_scheme()?;
        if original.eq_ignore_ascii_case(&perf) {
            return Ok(());
        }
        self.saved.original = Some(original.clone());
        self.saved.perf = Some(perf.clone());
        self.persist();
        if let Err(e) = set_active_scheme(&perf) {
            self.saved.original = None;
            self.saved.perf = None;
            self.persist();
            return Err(e);
        }
        self.emit(WatchEvent::PowerPlanSwitched { from: original, to: perf });
        Ok(())
    }

    fn restore_power(&mut self) {
        let (Some(original), perf) = (self.saved.original.take(), self.saved.perf.take()) else { return };
        // If the user picked another plan during the game, leave their choice alone.
        let ours = perf.is_some_and(|p| active_scheme().ok().is_some_and(|a| a.eq_ignore_ascii_case(&p)));
        if ours {
            match set_active_scheme(&original) {
                Ok(()) => self.emit(WatchEvent::PowerPlanRestored { to: original }),
                Err(e) => self.err(e),
            }
        }
        self.persist();
    }

    fn mute_toast(&mut self) -> Result<()> {
        let original = reg::read(Hive::CurrentUser, TOAST_KEY, TOAST_VALUE)?;
        if original == Some(RegData::Dword(0)) {
            return Ok(()); // already off
        }
        self.saved.toast = Some(ToastSaved { original });
        self.persist();
        reg::write(Hive::CurrentUser, TOAST_KEY, TOAST_VALUE, &RegData::Dword(0))?;
        self.emit(WatchEvent::NotificationsMuted);
        Ok(())
    }

    fn restore_toast(&mut self) {
        let Some(original) = self.saved.toast.take() else { return };
        match reg::restore(Hive::CurrentUser, TOAST_KEY, TOAST_VALUE, original.original.as_ref()) {
            Ok(()) => self.emit(WatchEvent::NotificationsRestored),
            Err(e) => {
                self.saved.toast = Some(original); // keep it for the next try
                self.err(e);
            }
        }
        self.persist();
    }

    fn restore_calm(&mut self) {
        if self.lowered.is_empty() {
            return;
        }
        let count = restore_background(&std::mem::take(&mut self.lowered));
        self.emit(WatchEvent::BackgroundRestored { count });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_round_trip() {
        for s in [ULTIMATE_PERFORMANCE, HIGH_PERFORMANCE] {
            assert_eq!(format_guid(&parse_guid(s).unwrap()), s);
        }
        assert_eq!(format_guid(&parse_guid("{8C5E7FDA-E8BF-4A96-9A85-A6E23A8C635C}").unwrap()), HIGH_PERFORMANCE);
        assert!(parse_guid("nope").is_err());
    }

    #[test]
    fn reads_active_scheme() {
        // Read-only: there is always an active plan.
        let g = active_scheme().unwrap();
        assert!(parse_guid(&g).is_ok());
        assert!(scheme_exists(&g));
    }

    #[test]
    fn background_app_matching() {
        let running: Vec<(u32, String)> = [(10, "Chrome.exe"), (11, "LeagueClientUx.exe"), (12, "AoE2DE_s.exe"), (13, "notepad.exe"), (14, "Spotify.exe"), (15, "explorer.exe")]
            .iter()
            .map(|(p, n)| (*p, n.to_string()))
            .collect();
        let c = calm_candidates(&running, &[14]);
        assert_eq!(c.iter().map(|(p, _)| *p).collect::<Vec<_>>(), vec![10, 11]);
        assert!(is_background_app("ms-teams.exe") && !is_background_app("leagueclient"));
        use windows_sys::Win32::System::Threading::*;
        assert!(priority_rank(IDLE_PRIORITY_CLASS) < priority_rank(BELOW_NORMAL_PRIORITY_CLASS));
        assert!(priority_rank(BELOW_NORMAL_PRIORITY_CLASS) < priority_rank(NORMAL_PRIORITY_CLASS));
        assert!(priority_rank(NORMAL_PRIORITY_CLASS) < priority_rank(ABOVE_NORMAL_PRIORITY_CLASS));
    }

    #[test]
    fn restore_skips_ended_and_reused_pids() {
        let lowered = vec![
            Lowered { pid: 10, name: "chrome.exe".into(), original_class: 32 },
            Lowered { pid: 11, name: "spotify.exe".into(), original_class: 32 },
            Lowered { pid: 12, name: "onedrive.exe".into(), original_class: 32768 },
        ];
        // 10 still chrome, 11 ended, 12 reused by another program.
        let running = vec![(10, "Chrome.exe".to_string()), (12, "notepad.exe".to_string())];
        let r = restore_candidates(&lowered, &running);
        assert_eq!(r.iter().map(|l| l.pid).collect::<Vec<_>>(), vec![10]);
    }

    #[test]
    fn session_file_round_trip_and_old_format() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("watcher-session.json");
        let f = SessionFile { original: Some(HIGH_PERFORMANCE.into()), perf: Some(ULTIMATE_PERFORMANCE.into()), toast: Some(ToastSaved { original: None }) };
        f.store(&p).unwrap();
        assert_eq!(SessionFile::load(&p), Some(f));
        let f2 = SessionFile { toast: Some(ToastSaved { original: Some(RegData::Dword(1)) }), ..Default::default() };
        f2.store(&p).unwrap();
        assert_eq!(SessionFile::load(&p).unwrap().toast, Some(ToastSaved { original: Some(RegData::Dword(1)) }));
        SessionFile::default().store(&p).unwrap();
        assert!(!p.exists(), "empty session removes the file");
        std::fs::write(&p, br#"{"original":"a","perf":"b"}"#).unwrap();
        let old = SessionFile::load(&p).unwrap();
        assert_eq!((old.original.as_deref(), old.perf.as_deref(), old.toast), (Some("a"), Some("b"), None));
    }

    #[test]
    fn watcher_starts_and_stops() {
        let d = tempfile::tempdir().unwrap();
        let h = start_with(WatchConfig {
            high_priority: false,
            power_plan: false,
            perf_scheme: None,
            calm_background: false,
            free_ram: false,
            quiet_notifications: false,
            state_dir: d.path().into(),
        });
        std::thread::sleep(Duration::from_millis(200));
        assert!(h.status().last_error.is_none());
        h.stop();
    }
}
