//! Slowdowns: what is using the PC right now (CPU, memory, disk per app; Windows services
//! by name instead of "Service Host"), a record of what has kept it busy over time
//! (%APPDATA%\SenseiDE\slowdowns.json), and plain advice for the usual suspects.
//!
//! Everything here works without administrator rights. Processes of other users and
//! protected system processes are counted where Windows allows it and skipped otherwise.

use crate::util;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

/// One app (all its processes together) or one Windows service.
#[derive(Clone, Debug, Default)]
pub struct AppUsage {
    /// Grouping key: the exe name in lower case, or "svc:<service name>".
    pub key: String,
    /// What people call it ("Google Chrome", "Windows Search").
    pub name: String,
    pub processes: u32,
    /// Share of the whole PC's CPU, 0-100.
    pub cpu: f32,
    /// Working set of all its processes.
    pub ram: u64,
    /// Disk and other I/O, bytes per second.
    pub io: u64,
    pub kind: Kind,
    /// SenseiDE may offer to close it (a normal app of this user).
    pub closable: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    App,
    Browser,
    Launcher,
    Sync,
    Chat,
    Windows,
    Service,
    Security,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::App => "App",
            Kind::Browser => "Browser",
            Kind::Launcher => "Game launcher",
            Kind::Sync => "Cloud sync",
            Kind::Chat => "Chat",
            Kind::Windows => "Windows",
            Kind::Service => "Windows service",
            Kind::Security => "Security",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct System {
    /// Whole-PC CPU use, 0-100.
    pub cpu: f32,
    pub ram_used: u64,
    pub ram_total: u64,
}

struct Known {
    exe: &'static str,
    name: &'static str,
    kind: Kind,
    tip: &'static str,
}

const fn k(exe: &'static str, name: &'static str, kind: Kind, tip: &'static str) -> Known {
    Known { exe, name, kind, tip }
}

const BROWSER_TIP: &str = "Each tab and extension runs as its own process. Close the tabs you are not using and turn off extensions you do not need.";

/// Apps people ask about, with what to do about them.
const KNOWN: &[Known] = &[
    k("chrome.exe", "Google Chrome", Kind::Browser, "Each tab and extension runs as its own process. Close the tabs you are not using, and turn off extensions you do not need at chrome://extensions. In Settings > System, turn off \"Continue running background apps when Google Chrome is closed\"."),
    k("msedge.exe", "Microsoft Edge", Kind::Browser, "Each tab and extension runs as its own process. Close unused tabs, remove extensions at edge://extensions, and in edge://settings/system turn off Startup boost and \"Continue running background extensions and apps\"."),
    k("firefox.exe", "Firefox", Kind::Browser, "Close the tabs you are not using. about:processes shows which tab or extension uses the most; remove heavy extensions at about:addons."),
    k("opera.exe", "Opera", Kind::Browser, BROWSER_TIP),
    k("brave.exe", "Brave", Kind::Browser, BROWSER_TIP),
    k("vivaldi.exe", "Vivaldi", Kind::Browser, BROWSER_TIP),
    k("msedgewebview2.exe", "Edge WebView (used inside other apps)", Kind::Windows, "Other apps (Widgets, Teams, Outlook and many launchers) draw their windows with it. Close the app that opened it to free this."),
    k("steamwebhelper.exe", "Steam web helper", Kind::Launcher, "Steam needs it to start the game. To make it lighter: Steam > Settings > Interface, turn off \"Enable GPU accelerated rendering in web views\" and smooth scrolling; close the Steam window while you play."),
    k("steam.exe", "Steam", Kind::Launcher, "Needed to start the game. Close the Steam window (it keeps running in the tray) so its store pages stop drawing."),
    k("epicgameslauncher.exe", "Epic Games Launcher", Kind::Launcher, "Not needed for AoE2. Quit it from the tray icon, and turn off \"Run when my computer starts\" in its settings."),
    k("eadesktop.exe", "EA app", Kind::Launcher, "Not needed for AoE2. Quit it from the tray icon, and turn off starting with Windows in its settings."),
    k("battle.net.exe", "Battle.net", Kind::Launcher, "Not needed for AoE2. In Settings > App, set \"When I launch a game\" to exit Battle.net completely."),
    k("riotclientservices.exe", "Riot Client", Kind::Launcher, "Not needed for AoE2. Quit it from the tray icon."),
    k("onedrive.exe", "OneDrive", Kind::Sync, "Syncing files uses disk and network. Click the OneDrive cloud icon > Settings (gear) > Pause syncing while you play."),
    k("dropbox.exe", "Dropbox", Kind::Sync, "Syncing uses disk and network. Click the Dropbox icon > your avatar > Pause syncing while you play."),
    k("googledrivefs.exe", "Google Drive", Kind::Sync, "Syncing uses disk and network. Click the Drive icon > gear > Pause syncing while you play."),
    k("discord.exe", "Discord", Kind::Chat, "If games stutter: Discord Settings > Advanced, turn off Hardware Acceleration, and Settings > Game Overlay, turn it off."),
    k("ms-teams.exe", "Microsoft Teams", Kind::Chat, "Quit it from the tray icon while you play, and turn off \"Auto-start Teams\" in its settings if you do not need it."),
    k("teams.exe", "Microsoft Teams (classic)", Kind::Chat, "Quit it from the tray icon while you play."),
    k("slack.exe", "Slack", Kind::Chat, "Quit it from the tray icon while you play."),
    k("zoom.exe", "Zoom", Kind::Chat, "Quit it from the tray icon when you are not in a call."),
    k("whatsapp.exe", "WhatsApp", Kind::Chat, "Close it while you play; your phone still gets messages."),
    k("spotify.exe", "Spotify", Kind::App, "Light while playing music. In Settings > Compatibility, turning off hardware acceleration can help weak PCs."),
    k("obs64.exe", "OBS Studio", Kind::App, "Recording or streaming costs CPU and GPU. Use the hardware (NVENC/AMF/QuickSync) encoder if you have one."),
    k("nvidia overlay.exe", "NVIDIA overlay", Kind::App, "Turn off the in-game overlay in the NVIDIA app if you do not record clips."),
    k("widgets.exe", "Windows Widgets", Kind::Windows, "Turn off Widgets: right-click the taskbar > Taskbar settings > Widgets off."),
    k("phoneexperiencehost.exe", "Phone Link", Kind::Windows, "If you do not use it: Settings > Bluetooth & devices > Mobile devices, turn off \"Allow this PC to access your mobile devices\"."),
    k("searchindexer.exe", "Windows Search indexing", Kind::Windows, "Indexes new files for search. It calms down after big copies or installs; leave it to finish."),
    k("msmpeng.exe", "Microsoft Defender scan", Kind::Security, "Scans usually finish in minutes. Big downloads and installs trigger them; let it finish rather than turning protection off."),
    k("mpdefendercoreservice.exe", "Microsoft Defender", Kind::Security, "Part of Windows Security. Let it run."),
    k("tiworker.exe", "Windows Update (installing)", Kind::Windows, "Installing updates. Let it finish, or pause updates for a week in Settings > Windows Update before a long session."),
    k("mousocoreworker.exe", "Windows Update (checking)", Kind::Windows, "Checking for updates. Pause updates for a week in Settings > Windows Update if it runs while you play."),
    k("compattelrunner.exe", "Windows compatibility check", Kind::Windows, "A scheduled Windows survey that runs once in a while and stops on its own."),
    k("dwm.exe", "Desktop Window Manager", Kind::Windows, "Draws every window. High use usually means many animated windows or a game in borderless mode."),
    k("explorer.exe", "Windows Explorer", Kind::Windows, "The taskbar and file windows. Close File Explorer windows you do not need."),
    k("audiodg.exe", "Windows audio", Kind::Windows, "Sound effects and enhancements. If high, turn off audio enhancements in Sound settings."),
    k("memory compression", "Memory compression", Kind::Windows, "Windows compressing memory because RAM is full. Close apps you are not using."),
];

/// Services worth naming when they are busy, with advice.
const KNOWN_SERVICES: &[(&str, &str)] = &[
    ("wuauserv", "Downloading or checking updates. Pause updates for a week in Settings > Windows Update before a long session."),
    ("UsoSvc", "Downloading or checking updates. Pause updates for a week in Settings > Windows Update before a long session."),
    ("BITS", "Background downloads (Windows Update, Store, Defender). It stops when they finish."),
    ("DoSvc", "Delivery Optimization shares updates with other PCs. Settings > Windows Update > Advanced options > Delivery Optimization: turn off \"Allow downloads from other PCs\"."),
    ("SysMain", "Preloads apps into memory. On an old hard drive it can keep the disk busy; on an SSD it is harmless."),
    ("WSearch", "Indexes files for search. It calms down after big copies or installs."),
    ("DiagTrack", "Sends diagnostic data to Microsoft. Settings > Privacy & security > Diagnostics: turn off optional diagnostic data."),
    ("WinDefend", "Microsoft Defender. Let it run."),
    ("Schedule", "Runs scheduled tasks. Usually brief."),
];

/// Never offered for closing: Windows itself, security, Steam (needed for the game), the
/// game and SenseiDE.
const PROTECTED: &[&str] = &[
    "system", "registry", "idle", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "lsaiso.exe",
    "svchost.exe", "dwm.exe", "explorer.exe", "fontdrvhost.exe", "sihost.exe", "ctfmon.exe", "audiodg.exe", "spoolsv.exe",
    "conhost.exe", "runtimebroker.exe", "searchhost.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe", "textinputhost.exe",
    "taskhostw.exe", "wmiprvse.exe", "dllhost.exe", "msmpeng.exe", "nissrv.exe", "securityhealthservice.exe", "securityhealthsystray.exe",
    "mpdefendercoreservice.exe", "memory compression", "tiworker.exe", "trustedinstaller.exe", "searchindexer.exe", "mousocoreworker.exe",
    "steam.exe", "steamwebhelper.exe", "steamservice.exe", "aoe2de_s.exe", "aoe2de.exe", "senseide.exe", "msedgewebview2.exe",
    "applicationframehost.exe", "lockapp.exe", "smartscreen.exe", "wudfhost.exe", "dashost.exe", "secure system",
];

fn known(exe_lower: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.exe == exe_lower)
}

/// What to do about this app or service, if SenseiDE knows it.
pub fn advice(key: &str) -> Option<&'static str> {
    if let Some(svc) = key.strip_prefix("svc:") {
        return KNOWN_SERVICES.iter().find(|(n, _)| n.eq_ignore_ascii_case(svc)).map(|(_, t)| *t);
    }
    known(key).map(|k| k.tip)
}

pub fn is_protected(exe_lower: &str) -> bool {
    PROTECTED.contains(&exe_lower)
}

/// "Discord.exe" -> "Discord" when nothing better is known.
fn pretty(exe: &str) -> String {
    let stem = exe.strip_suffix(".exe").or_else(|| exe.strip_suffix(".EXE")).unwrap_or(exe);
    let mut c = stem.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => stem.to_string(),
    }
}

/// The description in the exe's version resource ("Google Chrome"), if any.
fn file_description(path: &std::path::Path) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    let wp = util::wide_path(path);
    unsafe {
        let mut h = 0u32;
        let n = GetFileVersionInfoSizeW(wp.as_ptr(), &mut h);
        if n == 0 {
            return None;
        }
        let mut buf = vec![0u8; n as usize];
        if GetFileVersionInfoW(wp.as_ptr(), 0, n, buf.as_mut_ptr().cast()) == 0 {
            return None;
        }
        // First language/codepage pair.
        let mut p: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let q = util::wide(r"\VarFileInfo\Translation");
        if VerQueryValueW(buf.as_ptr().cast(), q.as_ptr(), &mut p, &mut len) == 0 || len < 4 {
            return None;
        }
        let lang = *(p as *const u16);
        let cp = *(p as *const u16).add(1);
        let q = util::wide(&format!(r"\StringFileInfo\{lang:04x}{cp:04x}\FileDescription"));
        if VerQueryValueW(buf.as_ptr().cast(), q.as_ptr(), &mut p, &mut len) == 0 || len == 0 {
            return None;
        }
        let s = std::slice::from_raw_parts(p as *const u16, len as usize);
        let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
        let d = String::from_utf16_lossy(&s[..end]).trim().to_string();
        (!d.is_empty() && d.len() < 60).then_some(d)
    }
}

fn ft(f: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}

/// Running services by process id: pid -> [(service name, display name)].
fn services_by_pid() -> HashMap<u32, Vec<(String, String)>> {
    use windows_sys::Win32::System::Services::*;
    let mut out: HashMap<u32, Vec<(String, String)>> = HashMap::new();
    unsafe {
        let scm = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_ENUMERATE_SERVICE);
        if scm.is_null() {
            return out;
        }
        let mut needed = 0u32;
        let mut count = 0u32;
        let mut resume = 0u32;
        let mut buf: Vec<u64> = vec![0; 64 * 1024];
        loop {
            let ok = EnumServicesStatusExW(
                scm,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_ACTIVE,
                buf.as_mut_ptr().cast(),
                (buf.len() * 8) as u32,
                &mut needed,
                &mut count,
                &mut resume,
                std::ptr::null(),
            );
            let items = std::slice::from_raw_parts(buf.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW, count as usize);
            for s in items {
                let name = wstr(s.lpServiceName);
                let display = wstr(s.lpDisplayName);
                out.entry(s.ServiceStatusProcess.dwProcessId).or_default().push((name, display));
            }
            if ok != 0 {
                break;
            }
            if windows_sys::Win32::Foundation::GetLastError() != windows_sys::Win32::Foundation::ERROR_MORE_DATA {
                break;
            }
            if needed as usize > buf.len() * 8 {
                buf = vec![0; needed as usize / 8 + 1];
            }
        }
        CloseServiceHandle(scm);
    }
    out
}

unsafe fn wstr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}

/// Keeps the previous CPU and I/O counters so each call reports what happened since the last.
pub struct Sampler {
    prev: HashMap<u32, (u64, u64)>,
    prev_sys: Option<(u64, u64, u64)>,
    prev_at: Option<Instant>,
    names: HashMap<String, String>,
    cpus: f64,
    me: u32,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    pub fn new() -> Self {
        Sampler {
            prev: HashMap::new(),
            prev_sys: None,
            prev_at: None,
            names: HashMap::new(),
            cpus: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64,
            me: std::process::id(),
        }
    }

    fn display_name(&mut self, exe_lower: &str, exe: &str, pid: u32) -> String {
        if let Some(k) = known(exe_lower) {
            return k.name.to_string();
        }
        if let Some(n) = self.names.get(exe_lower) {
            return n.clone();
        }
        let n = crate::game::process_image(pid).and_then(|p| file_description(&p)).unwrap_or_else(|| pretty(exe));
        self.names.insert(exe_lower.to_string(), n.clone());
        n
    }

    /// One reading. The first call has no CPU or I/O rates yet (they need two readings).
    pub fn sample(&mut self) -> (System, Vec<AppUsage>) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
        use windows_sys::Win32::System::Threading::*;

        let now = Instant::now();
        let dt = self.prev_at.map(|t| now.duration_since(t).as_secs_f64()).filter(|d| *d > 0.05);
        self.prev_at = Some(now);
        let services = services_by_pid();
        let mut apps: HashMap<String, AppUsage> = HashMap::new();
        let mut next = HashMap::new();
        let me_user = crate::watcher::own_user();

        for (pid, exe) in crate::game::processes() {
            if pid == 0 || pid == 4 || pid == self.me {
                continue;
            }
            let lower = exe.to_ascii_lowercase();
            if lower == "aoe2de_s.exe" || lower == "aoe2de.exe" {
                continue;
            }
            let (mut cpu, mut ram, mut io, mut own) = (0f32, 0u64, 0u64, false);
            unsafe {
                let mut h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid);
                if h.is_null() {
                    h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                }
                if !h.is_null() {
                    let z = std::mem::zeroed();
                    let (mut c, mut e, mut kt, mut ut) = (z, z, z, z);
                    let t = if GetProcessTimes(h, &mut c, &mut e, &mut kt, &mut ut) != 0 { ft(kt) + ft(ut) } else { 0 };
                    let mut ioc: IO_COUNTERS = std::mem::zeroed();
                    let b = if GetProcessIoCounters(h, &mut ioc) != 0 { ioc.ReadTransferCount + ioc.WriteTransferCount } else { 0 };
                    let mut mc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
                    mc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                    if K32GetProcessMemoryInfo(h, &mut mc, mc.cb) != 0 {
                        ram = mc.WorkingSetSize as u64;
                    }
                    if let (Some(dt), Some(&(pt, pb))) = (dt, self.prev.get(&pid)) {
                        cpu = ((t.saturating_sub(pt)) as f64 / 1e7 / dt / self.cpus * 100.0) as f32;
                        io = (b.saturating_sub(pb) as f64 / dt) as u64;
                    }
                    next.insert(pid, (t, b));
                    own = me_user.is_some() && crate::watcher::open_own(pid, 0, me_user.as_deref().unwrap()).map(|h2| CloseHandle(h2)).is_some();
                    CloseHandle(h);
                }
            }
            // Service hosts are split by the services they run.
            let (key, name, kind) = match (lower.as_str(), services.get(&pid)) {
                ("svchost.exe", Some(svcs)) if !svcs.is_empty() => {
                    let (n, d) = &svcs[0];
                    let label = if svcs.len() > 1 { format!("{d} and {} more", svcs.len() - 1) } else { d.clone() };
                    (format!("svc:{n}"), label, Kind::Service)
                }
                _ => {
                    let name = self.display_name(&lower, &exe, pid);
                    let kind = known(&lower).map(|k| k.kind).unwrap_or(Kind::App);
                    (lower.clone(), name, kind)
                }
            };
            let a = apps.entry(key.clone()).or_insert_with(|| AppUsage { key, name, kind, closable: own && !is_protected(&lower), ..Default::default() });
            a.processes += 1;
            a.cpu += cpu;
            a.ram += ram;
            a.io += io;
            if !own || is_protected(&lower) {
                a.closable = false;
            }
        }
        self.prev = next;

        let mut sys = System::default();
        unsafe {
            let z = std::mem::zeroed();
            let (mut idle, mut kern, mut user) = (z, z, z);
            if GetSystemTimes(&mut idle, &mut kern, &mut user) != 0 {
                let cur = (ft(idle), ft(kern), ft(user));
                if let Some((pi, pk, pu)) = self.prev_sys {
                    let total = (cur.1 - pk) + (cur.2 - pu);
                    if total > 0 {
                        sys.cpu = (100.0 * (1.0 - (cur.0 - pi) as f64 / total as f64)).clamp(0.0, 100.0) as f32;
                    }
                }
                self.prev_sys = Some(cur);
            }
            use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
            let mut m: MEMORYSTATUSEX = std::mem::zeroed();
            m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut m) != 0 {
                sys.ram_total = m.ullTotalPhys;
                sys.ram_used = m.ullTotalPhys - m.ullAvailPhys;
            }
        }
        let mut v: Vec<AppUsage> = apps.into_values().collect();
        v.iter_mut().for_each(|a| a.cpu = a.cpu.min(100.0));
        sort_by_load(&mut v, sys.ram_total);
        (sys, v)
    }
}

/// How much an app weighs on the PC: CPU first, then memory share and disk.
pub fn load_score(a: &AppUsage, ram_total: u64) -> f32 {
    let ram_pct = if ram_total > 0 { a.ram as f32 / ram_total as f32 * 100.0 } else { 0.0 };
    a.cpu + ram_pct * 0.4 + (a.io as f32 / 1_048_576.0) * 1.5
}

pub fn sort_by_load(v: &mut [AppUsage], ram_total: u64) {
    v.sort_by(|a, b| load_score(b, ram_total).total_cmp(&load_score(a, ram_total)));
}

// ---- Tracking over time -----------------------------------------------------------------------

/// An app counts as "busy" in a reading when it uses this much CPU or disk.
pub const BUSY_CPU: f32 = 10.0;
pub const BUSY_IO: u64 = 5 * 1_048_576;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Record {
    pub name: String,
    pub kind: Kind,
    /// Seconds this app was busy (over [`BUSY_CPU`] or [`BUSY_IO`]).
    pub busy_secs: f64,
    /// Seconds it was seen running at all.
    pub seen_secs: f64,
    /// CPU-seconds used, as a share of the whole PC (for the average).
    pub cpu_secs: f64,
    pub peak_cpu: f32,
    pub peak_ram: u64,
    pub last_busy: String,
}

impl Record {
    pub fn avg_cpu(&self) -> f32 {
        if self.seen_secs > 0.0 { (self.cpu_secs / self.seen_secs) as f32 } else { 0.0 }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tracker {
    /// When tracking started (RFC 3339).
    pub since: String,
    /// Seconds of readings in total.
    pub tracked_secs: f64,
    pub apps: HashMap<String, Record>,
}

impl Tracker {
    pub fn path() -> Result<PathBuf> {
        Ok(util::app_dir()?.join("slowdowns.json"))
    }

    pub fn load() -> Tracker {
        let t = Self::path().ok().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice::<Tracker>(&b).ok());
        t.unwrap_or_else(|| Tracker { since: util::now_string(), ..Default::default() })
    }

    pub fn save(&self) -> Result<()> {
        util::write_atomic(&Self::path()?, &serde_json::to_vec(self)?)
    }

    /// Adds one reading that covered `dt` seconds.
    pub fn update(&mut self, apps: &[AppUsage], dt: f64) {
        if dt <= 0.0 || dt > 60.0 {
            return;
        }
        if self.since.is_empty() {
            self.since = util::now_string();
        }
        self.tracked_secs += dt;
        let mut now = None;
        for a in apps {
            let r = self.apps.entry(a.key.clone()).or_default();
            r.name = a.name.clone();
            r.kind = a.kind;
            r.seen_secs += dt;
            r.cpu_secs += a.cpu as f64 * dt;
            r.peak_cpu = r.peak_cpu.max(a.cpu);
            r.peak_ram = r.peak_ram.max(a.ram);
            if a.cpu >= BUSY_CPU || a.io >= BUSY_IO {
                r.busy_secs += dt;
                r.last_busy = now.get_or_insert_with(util::now_string).clone();
            }
        }
    }

    /// Apps that were busy at some point, most busy time first.
    pub fn worst(&self, n: usize) -> Vec<(&String, &Record)> {
        let mut v: Vec<_> = self.apps.iter().filter(|(_, r)| r.busy_secs >= 1.0).collect();
        v.sort_by(|a, b| b.1.busy_secs.total_cmp(&a.1.busy_secs));
        v.truncate(n);
        v
    }

    pub fn reset(&mut self) {
        *self = Tracker { since: util::now_string(), ..Default::default() };
    }
}

/// Closes every process of this app that belongs to the current user. Returns how many
/// were closed. Windows parts, security, Steam, the game and SenseiDE are refused.
pub fn close(exe_key: &str) -> Result<u32> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{TerminateProcess, PROCESS_TERMINATE};
    if exe_key.starts_with("svc:") || is_protected(exe_key) {
        bail!("SenseiDE does not close this one: Windows or the game needs it.");
    }
    let Some(me) = crate::watcher::own_user() else { bail!("could not read your user account") };
    let mut n = 0;
    for (pid, exe) in crate::game::processes() {
        if !exe.eq_ignore_ascii_case(exe_key) || pid == std::process::id() {
            continue;
        }
        if let Some(h) = crate::watcher::open_own(pid, PROCESS_TERMINATE, &me) {
            unsafe {
                if TerminateProcess(h, 1) != 0 {
                    n += 1;
                }
                CloseHandle(h);
            }
        }
    }
    if n == 0 {
        bail!("Nothing was closed. It may belong to another user or already be gone.");
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(key: &str, cpu: f32, io: u64) -> AppUsage {
        AppUsage { key: key.into(), name: key.into(), cpu, io, processes: 1, ..Default::default() }
    }

    #[test]
    fn tracker_counts_busy_time() {
        let mut t = Tracker::default();
        t.update(&[app("chrome.exe", 30.0, 0), app("calc.exe", 1.0, 0)], 2.0);
        t.update(&[app("chrome.exe", 2.0, 0), app("onedrive.exe", 0.0, 20 * 1_048_576)], 2.0);
        assert_eq!(t.apps["chrome.exe"].busy_secs, 2.0);
        assert_eq!(t.apps["chrome.exe"].peak_cpu, 30.0);
        assert_eq!(t.apps["chrome.exe"].avg_cpu(), 16.0);
        assert_eq!(t.apps["onedrive.exe"].busy_secs, 2.0);
        let worst: Vec<&str> = t.worst(5).iter().map(|(k, _)| k.as_str()).collect();
        assert!(!worst.contains(&"calc.exe"));
        assert_eq!(worst.len(), 2);
        // A long gap (PC asleep) is not counted.
        t.update(&[app("chrome.exe", 50.0, 0)], 3600.0);
        assert_eq!(t.apps["chrome.exe"].busy_secs, 2.0);
    }

    #[test]
    fn protected_and_advice() {
        assert!(is_protected("svchost.exe") && is_protected("steam.exe") && is_protected("aoe2de_s.exe"));
        assert!(!is_protected("chrome.exe"));
        assert!(close("explorer.exe").is_err());
        assert!(close("svc:WSearch").is_err());
        assert!(advice("chrome.exe").is_some());
        assert!(advice("svc:wuauserv").is_some());
        assert_eq!(pretty("discord.exe"), "Discord");
    }

    #[test]
    fn sampler_reads_this_pc() {
        let mut s = Sampler::new();
        let (_, first) = s.sample();
        assert!(!first.is_empty());
        std::thread::sleep(std::time::Duration::from_millis(300));
        let (sys, _) = s.sample();
        assert!(sys.ram_total > 0 && sys.ram_used > 0);
    }
}
