//! "Game session" mode: a background thread that notices AoE2DE_s.exe starting (cheap Toolhelp
//! snapshot every 2 s), raises its priority and switches to a high-performance power scheme,
//! then puts the original scheme back when the game exits.
//!
//! If SenseiDE dies mid-session, `watcher-session.json` remembers the original scheme and the
//! next `start` puts it back once the game is closed.

use crate::game::{self, EXE};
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

// ---- the watcher -----------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct WatchConfig {
    pub high_priority: bool,
    pub power_plan: bool,
    pub perf_scheme: Option<String>,
    /// Where watcher-session.json lives (SenseiDE's app folder).
    pub state_dir: PathBuf,
}

impl From<&Settings> for WatchConfig {
    fn from(s: &Settings) -> Self {
        WatchConfig {
            high_priority: s.high_priority_while_playing,
            power_plan: s.power_plan_while_playing,
            perf_scheme: s.perf_scheme.clone(),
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
    GameExited { pid: u32 },
    Error(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WatchStatus {
    pub game_pid: Option<u32>,
    pub priority_raised: bool,
    /// Original scheme while the high-performance one is active.
    pub power_switched_from: Option<String>,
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
    /// Apply changed settings (e.g. the power tweak was toggled).
    pub fn update(&self, settings: &Settings) {
        let _ = self.ctl.send(Ctl::Update(WatchConfig::from(settings)));
    }
    /// Stop the thread; restores the original power plan if it is switched.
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
        .spawn(move || Session { cfg, events: ev_tx, status: st, pid: None, switched: None }.run(ctl_rx))
        .ok();
    WatcherHandle { events: ev_rx, ctl: ctl_tx, status, thread }
}

#[derive(Serialize, Deserialize)]
struct SessionFile {
    original: String,
    perf: String,
}

struct Session {
    cfg: WatchConfig,
    events: Sender<WatchEvent>,
    status: Arc<Mutex<WatchStatus>>,
    pid: Option<u32>,
    /// (original, perf) while switched.
    switched: Option<(String, String)>,
}

impl Session {
    fn session_file(&self) -> PathBuf {
        self.cfg.state_dir.join("watcher-session.json")
    }

    fn emit(&self, e: WatchEvent) {
        if let (WatchEvent::Error(msg), Ok(mut s)) = (&e, self.status.lock()) {
            s.last_error = Some(msg.clone());
        }
        let _ = self.events.send(e);
    }

    fn publish(&self) {
        if let Ok(mut s) = self.status.lock() {
            s.game_pid = self.pid;
            s.power_switched_from = self.switched.as_ref().map(|(o, _)| o.clone());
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
                    if !self.cfg.power_plan && self.switched.is_some() {
                        self.restore_power();
                    }
                }
                Ok(Ctl::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        self.restore_power();
        self.publish();
    }

    fn recover_crashed_session(&mut self) {
        let path = self.session_file();
        let Ok(bytes) = std::fs::read(&path) else { return };
        if !game::find_processes(EXE).is_empty() {
            // Still playing: adopt the session so it is restored on exit.
            if let Ok(f) = serde_json::from_slice::<SessionFile>(&bytes) {
                self.switched = Some((f.original, f.perf));
            }
            return;
        }
        if let Ok(f) = serde_json::from_slice::<SessionFile>(&bytes) {
            if active_scheme().ok().as_deref() == Some(f.perf.as_str()) {
                match set_active_scheme(&f.original) {
                    Ok(()) => self.emit(WatchEvent::PowerPlanRestored { to: f.original }),
                    Err(e) => self.emit(WatchEvent::Error(format!("{e:#}"))),
                }
            }
        }
        let _ = std::fs::remove_file(path);
    }

    fn tick(&mut self) {
        let pids = game::find_processes(EXE);
        if let Some(p) = self.pid {
            if !pids.contains(&p) {
                self.pid = None;
                self.restore_power();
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

    fn on_game_start(&mut self, pid: u32) {
        if self.cfg.high_priority {
            match raise_priority(pid) {
                Ok(_) => {
                    if let Ok(mut s) = self.status.lock() {
                        s.priority_raised = true;
                    }
                    self.emit(WatchEvent::PriorityRaised { pid });
                }
                Err(e) => self.emit(WatchEvent::Error(format!("{e:#}"))),
            }
        }
        if self.cfg.power_plan && self.switched.is_none() {
            if let Err(e) = self.switch_power() {
                self.emit(WatchEvent::Error(format!("{e:#}")));
            }
        }
    }

    fn switch_power(&mut self) -> Result<()> {
        let (perf, _) = ensure_perf_scheme(self.cfg.perf_scheme.as_deref())?;
        let original = active_scheme()?;
        if original.eq_ignore_ascii_case(&perf) {
            return Ok(());
        }
        let f = SessionFile { original: original.clone(), perf: perf.clone() };
        util::write_atomic(&self.session_file(), &serde_json::to_vec(&f)?)?;
        set_active_scheme(&perf)?;
        self.switched = Some((original.clone(), perf.clone()));
        self.emit(WatchEvent::PowerPlanSwitched { from: original, to: perf });
        Ok(())
    }

    fn restore_power(&mut self) {
        let Some((original, perf)) = self.switched.take() else { return };
        // If the user picked another plan during the game, leave their choice alone.
        if active_scheme().ok().is_some_and(|a| a.eq_ignore_ascii_case(&perf)) {
            match set_active_scheme(&original) {
                Ok(()) => self.emit(WatchEvent::PowerPlanRestored { to: original }),
                Err(e) => self.emit(WatchEvent::Error(format!("{e:#}"))),
            }
        }
        let _ = std::fs::remove_file(self.session_file());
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
    fn watcher_starts_and_stops() {
        let d = tempfile::tempdir().unwrap();
        let h = start_with(WatchConfig { high_priority: false, power_plan: false, perf_scheme: None, state_dir: d.path().into() });
        std::thread::sleep(Duration::from_millis(200));
        assert!(h.status().last_error.is_none());
        h.stop();
    }
}
