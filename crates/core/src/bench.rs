//! Benchmark: measures the running game's real frame times.
//!
//! A real-time ETW session listens to the Microsoft-Windows-DXGI provider and records every
//! `Present_Start` event (id 42) raised by AoE2DE_s.exe. One present = one frame, so the gap
//! between two consecutive presents is that frame's time. While the session runs, the game's
//! CPU time and working set are sampled every 250 ms.
//!
//! Timestamps: the session is started with `Wnode.ClientContext = 1` (QueryPerformanceCounter
//! clock) and consumed with `PROCESS_TRACE_MODE_RAW_TIMESTAMP`, so `EventHeader.TimeStamp` is
//! left as raw QPC ticks instead of being converted to FILETIME. Frame time in ms is then
//! `delta_ticks * 1000 / QueryPerformanceFrequency()`, and the capture window is bounded with
//! `QueryPerformanceCounter()` readings on the same clock.
//!
//! Real-time ETW sessions need an elevated process (or membership in "Performance Log Users");
//! otherwise [`capture`] fails with an error for which [`is_needs_admin`] returns true, and the
//! UI can rerun the capture in an elevated helper via [`capture_to_file`] / [`read_result_file`].

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, FILETIME, HANDLE, WAIT_TIMEOUT};
use windows_sys::Win32::System::Diagnostics::Etw::*;
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// Name of our ETW session (one at a time; a leftover one from a crashed run is replaced).
const SESSION_NAME: &str = "SenseiDE-Bench";
/// Our session's own GUID (any fixed value; only identifies the session).
const SESSION_GUID: GUID = GUID::from_u128(0x5e15e1de_0b3c_4d7a_9a61_2f6c7e8d9a10);
/// Microsoft-Windows-DXGI.
const DXGI_PROVIDER: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
/// DXGI `Present_Start`.
const PRESENT_START_ID: u16 = 42;
/// Fewer frames than this is not a usable measurement.
const MIN_FRAMES: usize = 30;
const SAMPLE_EVERY: Duration = Duration::from_millis(250);

// ---- public API -------------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CaptureOptions {
    /// How long to measure once the game is in front.
    pub seconds: u32,
    /// How long to wait for the game to run and come to the foreground before measuring.
    pub wait_for_focus_secs: u32,
}

impl Default for CaptureOptions {
    fn default() -> Self {
        Self { seconds: 30, wait_for_focus_secs: 15 }
    }
}

/// Errors callers may want to tell apart (wrapped in `anyhow::Error`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    /// Starting a real-time trace session was refused: rerun elevated.
    NeedsAdmin,
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::NeedsAdmin => {
                f.write_str("Measuring frame times needs administrator rights (or membership in \"Performance Log Users\").")
            }
        }
    }
}

impl std::error::Error for CaptureError {}

/// True when `e` (or anything in its chain) is [`CaptureError::NeedsAdmin`].
pub fn is_needs_admin(e: &anyhow::Error) -> bool {
    e.chain().any(|c| matches!(c.downcast_ref::<CaptureError>(), Some(CaptureError::NeedsAdmin)))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct BenchRun {
    /// Unique id (time based), used for the baseline reference.
    pub id: String,
    /// Caller fills it; empty by default.
    pub label: String,
    /// When the run finished (RFC 3339 local time).
    pub when: String,
    /// Game build; caller fills it.
    pub build: String,
    /// Measured duration in seconds.
    pub seconds: f64,
    /// Frame times measured (gaps between presents).
    pub frames: u64,
    pub avg_fps: f64,
    /// 1000 / (99th percentile frame time).
    pub low_1pct_fps: f64,
    pub avg_frame_ms: f64,
    pub p99_frame_ms: f64,
    pub max_frame_ms: f64,
    /// Game CPU time / wall time * 100 (100 = one full core).
    pub cpu_pct: f64,
    /// Highest working set seen during the run, in MB.
    pub peak_ram_mb: f64,
    /// Tweaks that were on during the run; caller fills it.
    pub tweaks_on: Vec<String>,
}

/// Stats from frame times in ms. `seconds` is stored as the run duration; the averages come
/// from the frame times themselves (so `avg_fps == 1000 / avg_frame_ms`).
/// Percentile: nearest rank on the sorted frame times.
pub fn summarize(frame_ms: &[f64], seconds: f64) -> BenchRun {
    let mut run = BenchRun { id: new_id(), when: crate::util::now_string(), seconds, ..Default::default() };
    let mut v: Vec<f64> = frame_ms.iter().copied().filter(|x| x.is_finite() && *x >= 0.0).collect();
    if v.is_empty() {
        return run;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    let total: f64 = v.iter().sum();
    run.frames = n as u64;
    run.avg_frame_ms = total / n as f64;
    run.avg_fps = if total > 0.0 { n as f64 * 1000.0 / total } else { 0.0 };
    let rank = ((0.99 * n as f64).ceil() as usize).clamp(1, n);
    run.p99_frame_ms = v[rank - 1];
    run.low_1pct_fps = if run.p99_frame_ms > 0.0 { 1000.0 / run.p99_frame_ms } else { 0.0 };
    run.max_frame_ms = v[n - 1];
    run
}

/// Waits up to `wait_for_focus_secs` for AoE2DE_s.exe to run and own the foreground window,
/// then measures for `seconds` (losing focus afterwards is fine). Errors when the game is not
/// running, never comes to the front, closes during the run, or fewer than 30 frames were seen.
pub fn capture(opts: &CaptureOptions) -> Result<BenchRun> {
    let deadline = Instant::now() + Duration::from_secs(opts.wait_for_focus_secs as u64);

    // 1. The game must be running.
    loop {
        if !crate::game::find_processes(crate::game::EXE).is_empty() {
            break;
        }
        if Instant::now() >= deadline {
            bail!("Age of Empires II: DE is not running. Start a game (or a replay) first.");
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    // 2. Start the trace now, so a missing-rights error shows before the user switches windows.
    let session = Session::start()?;

    // 3. Wait for the game window to be in front.
    let pid = loop {
        let pids = crate::game::find_processes(crate::game::EXE);
        if pids.is_empty() {
            bail!("Age of Empires II: DE closed before the benchmark started.");
        }
        if let Some(pid) = foreground_pid().filter(|p| pids.contains(p)) {
            break pid;
        }
        if Instant::now() >= deadline {
            bail!("The game window never came to the front. Switch to the game within {} s after starting the benchmark.", opts.wait_for_focus_secs);
        }
        std::thread::sleep(Duration::from_millis(100));
    };

    measure(session, pid, Duration::from_secs(opts.seconds.max(1) as u64))
}

/// For an elevated helper process: runs [`capture`] and writes the run, or `{"error": ...}`,
/// to `out` as JSON (atomically). Returns Ok once the file is written, also when the capture
/// itself failed (the error is in the file); Err only if the file could not be written.
pub fn capture_to_file(opts: &CaptureOptions, out: &Path) -> Result<()> {
    let file = match capture(opts) {
        Ok(run) => ResultFile::Ok(run),
        Err(e) => ResultFile::Err { error: format!("{e:#}"), needs_admin: is_needs_admin(&e) },
    };
    let json = serde_json::to_vec_pretty(&file)?;
    crate::util::write_atomic(out, &json)
}

/// Reads what [`capture_to_file`] wrote. A stored error comes back as an error with the same
/// message ([`is_needs_admin`] still works on it).
pub fn read_result_file(out: &Path) -> Result<BenchRun> {
    let bytes = std::fs::read(out).with_context(|| format!("reading {}", out.display()))?;
    match serde_json::from_slice::<ResultFile>(&bytes).with_context(|| format!("parsing {}", out.display()))? {
        ResultFile::Ok(run) => Ok(run),
        ResultFile::Err { needs_admin: true, .. } => Err(CaptureError::NeedsAdmin.into()),
        ResultFile::Err { error, .. } => Err(anyhow::anyhow!(error)),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum ResultFile {
    Err {
        error: String,
        #[serde(default)]
        needs_admin: bool,
    },
    Ok(BenchRun),
}

/// Saved runs: %APPDATA%\SenseiDE\bench.json.
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct BenchStore {
    pub runs: Vec<BenchRun>,
    /// Id of the run others are compared against.
    pub baseline: Option<String>,
}

impl BenchStore {
    pub fn path() -> Result<PathBuf> {
        Ok(crate::util::app_dir()?.join("bench.json"))
    }

    pub fn load() -> Result<Self> {
        Self::load_from(&Self::path()?)
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&Self::path()?)
    }

    /// A missing file is an empty store.
    pub fn load_from(path: &Path) -> Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("parsing {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        crate::util::write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }

    /// The baseline run, if set and still present.
    pub fn baseline_run(&self) -> Option<&BenchRun> {
        let id = self.baseline.as_deref()?;
        self.runs.iter().find(|r| r.id == id)
    }
}

// ---- measuring --------------------------------------------------------------------------------

fn new_id() -> String {
    use std::sync::atomic::AtomicU64;
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    // Strictly increasing within this process, even for runs made in the same millisecond.
    let mut prev = LAST.load(Ordering::Relaxed);
    loop {
        let next = now.max(prev + 1);
        match LAST.compare_exchange(prev, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return format!("run-{next}"),
            Err(p) => prev = p,
        }
    }
}

fn qpc_now() -> i64 {
    let mut t = 0i64;
    unsafe { QueryPerformanceCounter(&mut t) };
    t
}

fn qpc_freq() -> i64 {
    let mut f = 0i64;
    unsafe { QueryPerformanceFrequency(&mut f) };
    f.max(1)
}

/// Process that owns the foreground window.
fn foreground_pid() -> Option<u32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        (pid != 0).then_some(pid)
    }
}

/// Frame times (ms) from present timestamps (QPC ticks) inside `[from, to]`.
fn frame_times(mut stamps: Vec<i64>, from: i64, to: i64, freq: i64) -> Vec<f64> {
    stamps.retain(|&t| t >= from && t <= to);
    // Real-time delivery is per CPU buffer, so events can arrive slightly out of order.
    stamps.sort_unstable();
    stamps.windows(2).map(|w| (w[1] - w[0]) as f64 * 1000.0 / freq as f64).collect()
}

fn measure(session: Session, pid: u32, length: Duration) -> Result<BenchRun> {
    let proc = GameProcess::open(pid)?;
    session.ctx.pid.store(pid, Ordering::SeqCst);

    let t0 = Instant::now();
    let q0 = qpc_now();
    let cpu0 = proc.cpu_time();
    let mut peak = proc.working_set();
    let mut exited = false;
    let end = t0 + length;
    loop {
        let now = Instant::now();
        if now >= end {
            break;
        }
        std::thread::sleep(SAMPLE_EVERY.min(end - now));
        peak = peak.max(proc.working_set());
        if proc.exited() {
            exited = true;
            break;
        }
    }
    let cpu1 = proc.cpu_time();
    let q1 = qpc_now();
    let wall = t0.elapsed();

    // Stop the session; events still in its buffers are delivered before the consumer ends.
    let stamps = session.finish();
    if exited {
        bail!("The game closed during the benchmark.");
    }

    let freq = qpc_freq();
    let frames = frame_times(stamps, q0, q1, freq);
    if frames.len() < MIN_FRAMES {
        bail!(
            "Only {} frames were captured in {:.0} s. Keep the game running in front (not minimized) during the benchmark.",
            frames.len(),
            wall.as_secs_f64()
        );
    }

    let seconds = (q1 - q0) as f64 / freq as f64;
    let mut run = summarize(&frames, seconds);
    run.cpu_pct = match (cpu0, cpu1) {
        // Both in 100 ns units.
        (Some(a), Some(b)) if wall.as_nanos() > 0 => b.saturating_sub(a) as f64 / (wall.as_nanos() as f64 / 100.0) * 100.0,
        _ => 0.0,
    };
    run.peak_ram_mb = peak as f64 / (1024.0 * 1024.0);
    Ok(run)
}

/// Handle to the game process for CPU / memory samples.
struct GameProcess(HANDLE);

impl GameProcess {
    fn open(pid: u32) -> Result<Self> {
        use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_VM_READ};
        unsafe {
            let base = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
            let mut h = OpenProcess(base | PROCESS_VM_READ, 0, pid);
            if h.is_null() {
                h = OpenProcess(base, 0, pid);
            }
            if h.is_null() {
                bail!("could not open the game process (pid {pid}): {}", std::io::Error::last_os_error());
            }
            Ok(Self(h))
        }
    }

    /// Kernel + user time in 100 ns units.
    fn cpu_time(&self) -> Option<u64> {
        use windows_sys::Win32::System::Threading::GetProcessTimes;
        let ft = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
        unsafe {
            let (mut c, mut e, mut k, mut u) = std::mem::zeroed::<(FILETIME, FILETIME, FILETIME, FILETIME)>();
            (GetProcessTimes(self.0, &mut c, &mut e, &mut k, &mut u) != 0).then(|| ft(k) + ft(u))
        }
    }

    /// Current working set in bytes (0 if unavailable).
    fn working_set(&self) -> usize {
        use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
        unsafe {
            let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            m.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            if GetProcessMemoryInfo(self.0, &mut m, m.cb) != 0 { m.WorkingSetSize } else { 0 }
        }
    }

    fn exited(&self) -> bool {
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        unsafe { WaitForSingleObject(self.0, 0) != WAIT_TIMEOUT }
    }
}

impl Drop for GameProcess {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

// ---- ETW session ------------------------------------------------------------------------------

/// Shared with the event callback (lives in an Arc that the consumer thread also holds).
struct Ctx {
    /// Process whose presents are recorded; 0 = none yet, u32::MAX = every process.
    pid: AtomicU32,
    /// Present_Start timestamps (raw QPC ticks).
    stamps: Mutex<Vec<i64>>,
    /// (pid, timestamp) of every present when `pid == u32::MAX` (diagnostics only).
    all: Mutex<Vec<(u32, i64)>>,
}

fn guid_eq(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

unsafe extern "system" fn on_event(rec: *mut EVENT_RECORD) {
    // Must never panic: this runs inside ProcessTrace.
    let Some(rec) = rec.as_ref() else { return };
    let Some(ctx) = (rec.UserContext as *const Ctx).as_ref() else { return };
    let h = &rec.EventHeader;
    if h.EventDescriptor.Id != PRESENT_START_ID || !guid_eq(&h.ProviderId, &DXGI_PROVIDER) {
        return;
    }
    let want = ctx.pid.load(Ordering::Relaxed);
    if want == u32::MAX {
        if let Ok(mut v) = ctx.all.lock() {
            v.push((h.ProcessId, h.TimeStamp));
        }
    } else if want != 0 && h.ProcessId == want {
        if let Ok(mut v) = ctx.stamps.lock() {
            v.push(h.TimeStamp);
        }
    }
}

/// EVENT_TRACE_PROPERTIES followed by room for the session name and a log file name.
struct Props {
    buf: Vec<u64>,
}

impl Props {
    const NAME_ROOM: usize = 1024 * 2;

    fn new(with_logfile_room: bool) -> Self {
        let base = std::mem::size_of::<EVENT_TRACE_PROPERTIES>();
        let words = (base + Self::NAME_ROOM * 2).div_ceil(8);
        let mut p = Self { buf: vec![0u64; words] };
        let props = p.as_mut();
        props.Wnode.BufferSize = (words * 8) as u32;
        props.LoggerNameOffset = base as u32;
        if with_logfile_room {
            props.LogFileNameOffset = (base + Self::NAME_ROOM) as u32;
        }
        p
    }

    fn as_mut(&mut self) -> &mut EVENT_TRACE_PROPERTIES {
        // The buffer is 8-byte aligned and larger than the struct; all-zero is a valid value.
        unsafe { &mut *(self.buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES) }
    }

    fn ptr(&mut self) -> *mut EVENT_TRACE_PROPERTIES {
        self.buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES
    }
}

/// Stops the session with this name (ours or a leftover one). Returns the Win32 error code.
fn stop_session_by_name(name: &[u16]) -> u32 {
    let mut props = Props::new(true);
    unsafe { ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, name.as_ptr(), props.ptr(), EVENT_TRACE_CONTROL_STOP) }
}

/// Stops the controller session on drop (also on error and panic unwinding).
struct SessionGuard {
    name: Vec<u16>,
    handle: CONTROLTRACE_HANDLE,
    stopped: bool,
}

impl SessionGuard {
    fn stop(&mut self) {
        if !self.stopped {
            self.stopped = true;
            let mut props = Props::new(true);
            let rc = unsafe { ControlTraceW(self.handle, std::ptr::null(), props.ptr(), EVENT_TRACE_CONTROL_STOP) };
            if rc != 0 {
                stop_session_by_name(&self.name);
            }
        }
    }
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Closes the consumer handle on drop, which also makes ProcessTrace return.
struct ConsumerGuard(PROCESSTRACE_HANDLE);

impl Drop for ConsumerGuard {
    fn drop(&mut self) {
        unsafe { CloseTrace(self.0) };
    }
}

/// A running real-time session with the DXGI provider enabled and a consumer thread.
struct Session {
    ctx: Arc<Ctx>,
    thread: Option<std::thread::JoinHandle<()>>,
    controller: SessionGuard,
    consumer: Option<ConsumerGuard>,
}

impl Session {
    fn start() -> Result<Self> {
        let name = crate::util::wide(SESSION_NAME);
        let mut handle = CONTROLTRACE_HANDLE { Value: 0 };
        let mut rc = start_trace(&name, &mut handle);
        if rc == ERROR_ALREADY_EXISTS {
            // Leftover from a run that was killed: stop it and try again.
            stop_session_by_name(&name);
            rc = start_trace(&name, &mut handle);
        }
        match rc {
            0 => {}
            ERROR_ACCESS_DENIED => return Err(CaptureError::NeedsAdmin.into()),
            e => bail!("could not start the frame-time trace (StartTrace error {e}: {})", std::io::Error::from_raw_os_error(e as i32)),
        }
        let controller = SessionGuard { name: name.clone(), handle, stopped: false };

        let rc = unsafe {
            EnableTraceEx2(
                handle,
                &DXGI_PROVIDER,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                TRACE_LEVEL_VERBOSE as u8,
                u64::MAX, // any keyword; Present_Start is filtered in the callback
                0,
                0,
                std::ptr::null(),
            )
        };
        match rc {
            0 => {}
            ERROR_ACCESS_DENIED => return Err(CaptureError::NeedsAdmin.into()),
            e => bail!("could not enable the DXGI provider (EnableTraceEx2 error {e}: {})", std::io::Error::from_raw_os_error(e as i32)),
        }

        let ctx = Arc::new(Ctx { pid: AtomicU32::new(0), stamps: Mutex::new(Vec::new()), all: Mutex::new(Vec::new()) });
        let mut logger_name = name.clone();
        let consumer = unsafe {
            let mut lf: EVENT_TRACE_LOGFILEW = std::mem::zeroed();
            lf.LoggerName = logger_name.as_mut_ptr();
            lf.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD | PROCESS_TRACE_MODE_RAW_TIMESTAMP;
            lf.Anonymous2.EventRecordCallback = Some(on_event);
            lf.Context = Arc::as_ptr(&ctx) as *mut core::ffi::c_void;
            OpenTraceW(&mut lf)
        };
        // INVALID_PROCESSTRACE_HANDLE: all ones (64-bit) or 0x00000000FFFFFFFF (32-bit).
        if consumer.Value == u64::MAX || consumer.Value == u32::MAX as u64 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) {
                return Err(CaptureError::NeedsAdmin.into());
            }
            bail!("could not open the frame-time trace (OpenTrace: {err})");
        }
        let consumer = ConsumerGuard(consumer);

        let handle_value = consumer.0.Value;
        let keep = Arc::clone(&ctx);
        let thread = std::thread::Builder::new()
            .name("sensei-bench-etw".into())
            .spawn(move || {
                let _ctx = keep; // the callback's context stays alive while ProcessTrace runs
                let h = PROCESSTRACE_HANDLE { Value: handle_value };
                unsafe { ProcessTrace(&h, 1, std::ptr::null(), std::ptr::null()) };
            })
            .context("starting the trace thread")?;

        Ok(Self { ctx, thread: Some(thread), controller, consumer: Some(consumer) })
    }

    /// Stops the session, waits for the consumer to drain, and returns the recorded stamps.
    fn finish(mut self) -> Vec<i64> {
        self.shutdown();
        std::mem::take(&mut *self.ctx.stamps.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn shutdown(&mut self) {
        self.controller.stop();
        // ProcessTrace returns once the stopped session's last buffers are delivered.
        if !wait_thread(&mut self.thread, Duration::from_secs(3)) {
            self.consumer.take();
            wait_thread(&mut self.thread, Duration::from_secs(2));
        }
        self.consumer.take();
        // A thread still stuck in ProcessTrace is detached; it holds its own Arc to the context.
        self.thread.take();
    }

    /// Diagnostics: records presents from every process for `length` (see the ignored test).
    #[cfg(test)]
    fn sample_all(mut self, length: Duration) -> Vec<(u32, i64)> {
        self.ctx.pid.store(u32::MAX, Ordering::SeqCst);
        std::thread::sleep(length);
        self.shutdown();
        std::mem::take(&mut *self.ctx.all.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Joins the thread if it finishes within `timeout`. True when joined (or there was none).
fn wait_thread(t: &mut Option<std::thread::JoinHandle<()>>, timeout: Duration) -> bool {
    let end = Instant::now() + timeout;
    while let Some(h) = t.as_ref() {
        if h.is_finished() {
            let _ = t.take().map(|h| h.join());
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

fn start_trace(name: &[u16], handle: &mut CONTROLTRACE_HANDLE) -> u32 {
    let mut props = Props::new(false);
    let p = props.as_mut();
    p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    p.Wnode.ClientContext = 1; // QueryPerformanceCounter timestamps
    p.Wnode.Guid = SESSION_GUID;
    p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    p.BufferSize = 64; // KB
    p.MinimumBuffers = 4;
    p.MaximumBuffers = 64;
    p.FlushTimer = 1; // seconds
    unsafe { StartTraceW(handle, name.as_ptr(), props.ptr()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.05
    }

    #[test]
    fn steady_60() {
        let frames = vec![16.667; 600];
        let r = summarize(&frames, 10.0);
        assert_eq!(r.frames, 600);
        assert!(close(r.avg_fps, 60.0), "{}", r.avg_fps);
        assert!(close(r.low_1pct_fps, 60.0), "{}", r.low_1pct_fps);
        assert!(close(r.avg_frame_ms, 16.667));
        assert!(close(r.max_frame_ms, 16.667));
        assert_eq!(r.seconds, 10.0);
        assert!(r.id.starts_with("run-") && !r.when.is_empty());
    }

    #[test]
    fn spikes_pull_down_low_1pct() {
        // 1000 frames, 20 of them 50 ms spikes (2% > 1%), so p99 lands on a spike.
        let mut frames = vec![10.0; 980];
        frames.extend(std::iter::repeat_n(50.0, 20));
        let r = summarize(&frames, 10.8);
        assert!(close(r.p99_frame_ms, 50.0));
        assert!(close(r.low_1pct_fps, 20.0));
        assert!(close(r.max_frame_ms, 50.0));
        assert!(close(r.avg_frame_ms, 10.8));
        assert!(r.avg_fps < 100.0 && r.avg_fps > 90.0);

        // Only 5 spikes (0.5%): p99 stays on the normal frames.
        let mut frames = vec![10.0; 995];
        frames.extend(std::iter::repeat_n(80.0, 5));
        let r = summarize(&frames, 10.35);
        assert!(close(r.p99_frame_ms, 10.0));
        assert!(close(r.low_1pct_fps, 100.0));
        assert!(close(r.max_frame_ms, 80.0));
    }

    #[test]
    fn empty_and_bad_values() {
        let r = summarize(&[], 5.0);
        assert_eq!(r.frames, 0);
        assert_eq!(r.avg_fps, 0.0);
        let r = summarize(&[f64::NAN, -1.0, 20.0], 1.0);
        assert_eq!(r.frames, 1);
        assert!(close(r.avg_fps, 50.0));
    }

    #[test]
    fn frame_times_from_stamps() {
        // 10 MHz clock, presents every 160_000 ticks (16 ms), delivered out of order,
        // plus stamps outside the window.
        let freq = 10_000_000;
        let mut stamps: Vec<i64> = (0..10).map(|i| 1_000_000 + i * 160_000).collect();
        stamps.swap(2, 5);
        stamps.push(10); // before
        stamps.push(9_000_000_000); // after
        let ft = frame_times(stamps, 1_000_000, 3_000_000, freq);
        assert_eq!(ft.len(), 9);
        assert!(ft.iter().all(|&f| close(f, 16.0)));
    }

    #[test]
    fn ids_unique() {
        let a = new_id();
        let b = new_id();
        assert_ne!(a, b);
    }

    #[test]
    fn store_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("bench.json");
        assert_eq!(BenchStore::load_from(&p).unwrap(), BenchStore::default());

        let mut run = summarize(&[16.0; 100], 1.6);
        run.label = "Before tweaks".into();
        run.build = "101.103.57257.0".into();
        run.tweaks_on = vec!["render_scale".into()];
        run.cpu_pct = 63.5;
        run.peak_ram_mb = 2048.25;
        let store = BenchStore { baseline: Some(run.id.clone()), runs: vec![run.clone(), summarize(&[20.0; 50], 1.0)] };
        store.save_to(&p).unwrap();
        let back = BenchStore::load_from(&p).unwrap();
        assert_eq!(back, store);
        assert_eq!(back.baseline_run(), Some(&run));
    }

    #[test]
    fn result_file_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("result.json");

        let run = summarize(&[16.0; 100], 1.6);
        crate::util::write_atomic(&p, &serde_json::to_vec(&ResultFile::Ok(run.clone())).unwrap()).unwrap();
        assert_eq!(read_result_file(&p).unwrap(), run);

        crate::util::write_atomic(&p, br#"{"error":"The game closed during the benchmark."}"#).unwrap();
        let e = read_result_file(&p).unwrap_err();
        assert!(!is_needs_admin(&e));
        assert_eq!(e.to_string(), "The game closed during the benchmark.");

        crate::util::write_atomic(&p, &serde_json::to_vec(&ResultFile::Err { error: "x".into(), needs_admin: true }).unwrap()).unwrap();
        assert!(is_needs_admin(&read_result_file(&p).unwrap_err()));
    }

    #[test]
    fn needs_admin_survives_context() {
        let e: anyhow::Error = CaptureError::NeedsAdmin.into();
        assert!(is_needs_admin(&e));
        assert!(is_needs_admin(&e.context("benchmark")));
        assert!(!is_needs_admin(&anyhow::anyhow!("other")));
    }

    /// Without the game running this must fail fast with a clear message.
    #[test]
    fn capture_without_game() {
        if !crate::game::find_processes(crate::game::EXE).is_empty() {
            return; // game is running: covered by the ignored live test
        }
        let t = Instant::now();
        let e = capture(&CaptureOptions { seconds: 5, wait_for_focus_secs: 0 }).unwrap_err();
        assert!(e.to_string().contains("not running"), "{e}");
        assert!(t.elapsed() < Duration::from_secs(1));

        let t = Instant::now();
        let e = capture(&CaptureOptions { seconds: 5, wait_for_focus_secs: 1 }).unwrap_err();
        assert!(e.to_string().contains("not running"), "{e}");
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    /// Live: starts the ETW session and lists which processes presented during 3 s.
    /// `cargo test -p sensei-core -- --ignored etw_any --nocapture` (elevated for real data).
    #[test]
    #[ignore]
    fn etw_any_process() {
        match Session::start() {
            Err(e) if is_needs_admin(&e) => eprintln!("needs admin (expected when not elevated): {e}"),
            Err(e) => panic!("{e:#}"),
            Ok(s) => {
                let all = s.sample_all(Duration::from_secs(3));
                let mut per: std::collections::BTreeMap<u32, usize> = Default::default();
                for (pid, _) in &all {
                    *per.entry(*pid).or_default() += 1;
                }
                let names: std::collections::HashMap<u32, String> = crate::game::processes().into_iter().collect();
                for (pid, n) in per {
                    eprintln!("{pid:>6} {:<30} {n} presents", names.get(&pid).map(String::as_str).unwrap_or("?"));
                }
            }
        }
        // The session must be gone afterwards.
        let name = crate::util::wide(SESSION_NAME);
        assert_ne!(stop_session_by_name(&name), 0, "session was left running");
    }

    /// Live: a real 10 s capture of the game (switch to it within 15 s).
    #[test]
    #[ignore]
    fn live_capture() {
        match capture(&CaptureOptions { seconds: 10, wait_for_focus_secs: 15 }) {
            Ok(r) => eprintln!("{r:#?}"),
            Err(e) => eprintln!("capture failed (needs_admin={}): {e:#}", is_needs_admin(&e)),
        }
    }
}
