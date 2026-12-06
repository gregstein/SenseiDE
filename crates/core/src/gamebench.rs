//! The game's own benchmark, run for you.
//!
//! AoE2:DE ships a recorded 8-player late game (`resources\_common\performance\benchmark.aoe2spgame`)
//! that it plays back from Options > Graphics > "Ranked Benchmark Test". The result is the score
//! shown at the end (ranked matchmaking asks for a minimum) and is stored as the `PC Rating`
//! registry value, multiplied by 1000 (1238.7 is stored as 1238737; -1 means never run).
//!
//! The game has no command-line switch for it, so [`run`] does what a player would do: start the
//! game if needed, click the gear on the main menu, Options, the Graphics tab and the benchmark
//! button, then wait for the new score. Buttons are found by reading the window with Windows' own
//! text recognition (labels come from the game's own string files, so other languages work), and
//! the gear (which has no text) by the green Xbox tile next to it. Clicks are real mouse clicks,
//! because the game ignores posted window messages. Nothing in the game or its files is changed.

use crate::game::{GameInstall, EXE};
use crate::reg::{self, Hive};
use crate::tweaks::GAME_KEY;
use crate::util;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const SCORE_VALUE: &str = "PC Rating";
const WINDOW_TITLE: &str = "Age of Empires II: Definitive Edition";

/// The recorded game the benchmark plays.
pub fn replay_file(game: &GameInstall) -> PathBuf {
    game.dir.join(r"resources\_common\performance\benchmark.aoe2spgame")
}

/// The last score the game saved (None if the benchmark never ran).
pub fn last_score() -> Option<f64> {
    let v = reg::read_dword(Hive::CurrentUser, GAME_KEY, SCORE_VALUE).ok().flatten()?;
    score_from_raw(v)
}

fn score_from_raw(v: u32) -> Option<f64> {
    let v = v as i32;
    (v > 0).then(|| (v as f64 / 100.0).round() / 10.0)
}

// ---- Saved results ----------------------------------------------------------------------------

/// One benchmark score, kept in %APPDATA%\SenseiDE\game_bench.json.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Score {
    pub when: String,
    pub score: f64,
    /// Titles of the Boost tweaks that were on.
    #[serde(default)]
    pub tweaks_on: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Scores {
    pub runs: Vec<Score>,
}

impl Scores {
    fn path() -> Result<PathBuf> {
        Ok(util::app_dir()?.join("game_bench.json"))
    }
    pub fn load() -> Scores {
        Scores::path().ok().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) -> Result<()> {
        util::write_atomic(&Scores::path()?, &serde_json::to_vec_pretty(self)?)
    }
    pub fn add(&mut self, s: Score) -> Result<()> {
        self.runs.push(s);
        if self.runs.len() > 50 {
            self.runs.remove(0);
        }
        self.save()
    }
}

// ---- Labels in the game's language ------------------------------------------------------------

/// Button texts to look for, in the game's language plus English.
#[derive(Clone, Debug, Default)]
pub struct Labels {
    pub options: Vec<String>,
    pub graphics: Vec<String>,
    pub run: Vec<String>,
    pub ok: Vec<String>,
}

/// Steam language name -> the game's resources folder.
fn lang_folder(steam: &str) -> &'static str {
    match steam {
        "french" => "fr",
        "german" => "de",
        "spanish" => "es",
        "latam" => "mx",
        "italian" => "it",
        "japanese" => "jp",
        "koreana" => "ko",
        "polish" => "pl",
        "brazilian" | "portuguese" => "br",
        "russian" => "ru",
        "turkish" => "tr",
        "tchinese" => "tw",
        "schinese" => "zh",
        "vietnamese" => "vi",
        "hindi" => "hi",
        "malay" => "ms",
        _ => "en",
    }
}

pub(crate) fn game_language(game: &GameInstall) -> &'static str {
    let acf = game.dir.parent().and_then(|common| common.parent()).map(|apps| apps.join(format!("appmanifest_{}.acf", crate::game::APP_ID)));
    let text = acf.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let lang = text
        .lines()
        .find(|l| l.trim_start().starts_with("\"language\""))
        .and_then(|l| l.split('"').nth(3))
        .unwrap_or("english")
        .to_ascii_lowercase();
    lang_folder(&lang)
}

/// `KEY "text"` lines of a key-value strings file, for the wanted keys.
fn read_strings(path: &Path, keys: &[&str], out: &mut Vec<(String, String)>) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    for line in text.lines() {
        let Some((k, rest)) = line.split_once(char::is_whitespace) else { continue };
        if keys.contains(&k) {
            if let Some(v) = rest.trim().strip_prefix('"').and_then(|r| r.split('"').next()) {
                out.push((k.to_string(), v.to_string()));
            }
        }
    }
}

const OPTIONS_KEYS: [&str; 5] = ["8800", "9274", "9431", "9506", "10017"];
const GRAPHICS_KEYS: [&str; 2] = ["IDS_OPTIONS_GRAPHICS", "4061"];
const RUN_KEYS: [&str; 1] = ["IDS_OPTIONS_RUN_BENCHMARK"];
const OK_KEYS: [&str; 3] = ["4001", "9858", "IDS_REPORTING_OK"];

pub fn labels(game: &GameInstall) -> Labels {
    let mut found = Vec::new();
    let all: Vec<&str> = OPTIONS_KEYS.iter().chain(&GRAPHICS_KEYS).chain(&RUN_KEYS).chain(&OK_KEYS).copied().collect();
    let mut langs = vec![game_language(game)];
    if langs[0] != "en" {
        langs.push("en");
    }
    for l in langs {
        read_strings(&game.dir.join(format!(r"resources\{l}\strings\key-value\key-value-strings-utf8.txt")), &all, &mut found);
    }
    let pick = |keys: &[&str], fallback: &str| {
        let mut v: Vec<String> = found.iter().filter(|(k, _)| keys.contains(&k.as_str())).map(|(_, t)| t.clone()).collect();
        v.push(fallback.to_string());
        v.sort();
        v.dedup();
        v
    };
    Labels {
        options: pick(&OPTIONS_KEYS, "Options"),
        graphics: pick(&GRAPHICS_KEYS, "Graphics"),
        run: pick(&RUN_KEYS, "Ranked Benchmark Test"),
        ok: pick(&OK_KEYS, "OK"),
    }
}

// ---- Text matching -----------------------------------------------------------------------------

/// Lowercase letters and digits only ("Gråbhics" -> "gråbhics"), with the digits text
/// recognition mixes up with letters folded in ("0K" reads as "ok").
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            '0' => 'o',
            '1' => 'l',
            _ => c,
        })
        .collect()
}

fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + (ca != cb) as usize).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// The whole OCR line reads as this label (small reading slips allowed: 1 per 4 letters).
pub fn same_text(ocr: &str, label: &str) -> bool {
    let (a, b) = (norm(ocr), norm(label));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    distance(&a, &b) <= (b.chars().count() / 4).max(if b.chars().count() >= 4 { 1 } else { 0 })
}

// ---- Window, capture, OCR, input ---------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    /// Centre, in window client pixels.
    pub x: i32,
    pub y: i32,
}

struct Shot {
    w: usize,
    h: usize,
    /// BGRA, top-down.
    px: Vec<u8>,
}

/// The game's visible main window. The game keeps its small loading window around, hidden,
/// with the same title, so every window is checked and the largest visible one wins.
fn game_window() -> Option<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClientRect, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible};
    struct Ctx {
        pids: Vec<u32>,
        best: Option<(HWND, i64)>,
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let ctx = &mut *(l as *mut Ctx);
        if IsWindowVisible(h) == 0 {
            return 1;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        if !ctx.pids.contains(&pid) {
            return 1;
        }
        let mut buf = [0u16; 128];
        let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
        if String::from_utf16_lossy(&buf[..n.max(0) as usize]) != WINDOW_TITLE {
            return 1;
        }
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let area = (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
        if ctx.best.is_none_or(|b| area > b.1) {
            ctx.best = Some((h, area));
        }
        1
    }
    let mut ctx = Ctx { pids: crate::game::find_processes(EXE), best: None };
    if ctx.pids.is_empty() {
        return None;
    }
    // SAFETY: the callback only runs during EnumWindows and gets a pointer to `ctx`.
    unsafe { EnumWindows(Some(each), &mut ctx as *mut Ctx as LPARAM) };
    ctx.best.map(|b| b.0)
}

/// The game is still running: while it loads it swaps its small loading window for the real
/// one, so for a moment it may have no visible window at all.
fn game_alive() -> bool {
    !crate::game::find_processes(EXE).is_empty()
}

/// Waits for the game's window. Fails only once the game process itself has been gone for a
/// few seconds (it may be between its loading window and its main window).
fn wait_window(cancel: &AtomicBool) -> Result<windows_sys::Win32::Foundation::HWND> {
    let mut gone_since: Option<Instant> = None;
    loop {
        if let Some(h) = game_window() {
            return Ok(h);
        }
        if cancel.load(Ordering::Relaxed) {
            bail!("Stopped.");
        }
        if game_alive() {
            gone_since = None;
        } else if gone_since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(10) {
            bail!("The game closed.");
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// The window's client area, drawn by the game itself (works while it is behind other windows).
fn capture(h: windows_sys::Win32::Foundation::HWND) -> Option<Shot> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::Storage::Xps::PrintWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let (w, hh) = (r.right - r.left, r.bottom - r.top);
        if w < 200 || hh < 200 {
            return None;
        }
        let screen = GetDC(std::ptr::null_mut());
        let mem = CreateCompatibleDC(screen);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -hh;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(mem, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let mut shot = None;
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(mem, bmp);
            // PW_CLIENTONLY | PW_RENDERFULLCONTENT
            if PrintWindow(h, mem, 1 | 2) != 0 {
                let n = (w * hh * 4) as usize;
                let mut px = std::slice::from_raw_parts(bits as *const u8, n).to_vec();
                for p in px.chunks_exact_mut(4) {
                    p[3] = 255;
                }
                shot = Some(Shot { w: w as usize, h: hh as usize, px });
            }
            SelectObject(mem, old);
            DeleteObject(bmp);
        }
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);
        shot
    }
}

fn ocr(shot: &Shot) -> Result<Vec<Line>> {
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    let writer = DataWriter::new()?;
    writer.WriteBytes(&shot.px)?;
    let buf = writer.DetachBuffer()?;
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(&buf, BitmapPixelFormat::Bgra8, shot.w as i32, shot.h as i32)?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().context("Windows text recognition is not available")?;
    let result = engine.RecognizeAsync(&bmp)?.get()?;
    let lines = result.Lines()?;
    let mut out = Vec::new();
    for i in 0..lines.Size()? {
        let line = lines.GetAt(i)?;
        let words = line.Words()?;
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for j in 0..words.Size()? {
            let r = words.GetAt(j)?.BoundingRect()?;
            x0 = x0.min(r.X);
            y0 = y0.min(r.Y);
            x1 = x1.max(r.X + r.Width);
            y1 = y1.max(r.Y + r.Height);
        }
        if x0 <= x1 {
            out.push(Line { text: line.Text()?.to_string(), x: ((x0 + x1) / 2.0) as i32, y: ((y0 + y1) / 2.0) as i32 });
        }
    }
    Ok(out)
}

/// The gear on the main menu: the tile left of the green Xbox tile in the top-right corner.
fn find_gear(shot: &Shot) -> Option<(i32, i32)> {
    let (w, h) = (shot.w, shot.h);
    let (mut x0, mut y0, mut x1, mut y1, mut n) = (usize::MAX, usize::MAX, 0, 0, 0usize);
    for y in 0..h / 4 {
        for x in w / 2..w {
            let i = (y * w + x) * 4;
            let (b, g, r) = (shot.px[i] as i32, shot.px[i + 1] as i32, shot.px[i + 2] as i32);
            if g > 80 && r < 80 && b < 40 && g - r > 40 {
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
                n += 1;
            }
        }
    }
    if n == 0 {
        return None;
    }
    let (tw, th) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
    // A square tile about 3.7% of the window height, mostly green.
    let size_ok = (tw / th - 1.0).abs() < 0.3 && th > h as f32 * 0.02 && th < h as f32 * 0.08;
    if !size_ok || (n as f32) < tw * th * 0.4 {
        return None;
    }
    let cx = (x0 + x1) as f32 / 2.0;
    Some(((cx - tw * 1.24) as i32, ((y0 + y1) / 2) as i32))
}

fn bring_to_front(h: windows_sys::Win32::Foundation::HWND) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP, VK_MENU};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};
    unsafe {
        if GetForegroundWindow() == h {
            return true;
        }
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        // A tap of Alt lets this process hand the foreground to the game.
        keybd_event(VK_MENU as u8, 0, 0, 0);
        keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
        SetForegroundWindow(h);
        std::thread::sleep(Duration::from_millis(400));
        GetForegroundWindow() == h
    }
}

/// A real click at client point (x, y); the pointer goes back where it was.
fn click(h: windows_sys::Win32::Foundation::HWND, x: i32, y: i32) -> Result<()> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{mouse_event, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos};
    if !bring_to_front(h) {
        bail!("the game window could not be brought to the front");
    }
    unsafe {
        let mut was = POINT { x: 0, y: 0 };
        GetCursorPos(&mut was);
        let mut p = POINT { x, y };
        ClientToScreen(h, &mut p);
        SetCursorPos(p.x, p.y);
        std::thread::sleep(Duration::from_millis(150));
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        std::thread::sleep(Duration::from_millis(70));
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        std::thread::sleep(Duration::from_millis(150));
        SetCursorPos(was.x, was.y);
    }
    Ok(())
}

// ---- The run ----------------------------------------------------------------------------------

/// Where a run is, for the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Starting,
    Loading,
    OpeningOptions,
    Running,
}

impl Stage {
    pub fn text(self) -> &'static str {
        match self {
            Stage::Starting => "Starting the game...",
            Stage::Loading => "The game is loading. Waiting for its main menu...",
            Stage::OpeningOptions => "Opening Options > Graphics...",
            Stage::Running => "The game is playing the benchmark (about 1 minute). Leave the mouse and keyboard alone.",
        }
    }
}

fn find<'a>(lines: &'a [Line], labels: &[String]) -> Option<&'a Line> {
    lines.iter().find(|l| labels.iter().any(|t| same_text(&l.text, t)))
}

/// Starts the game if needed and runs its benchmark; returns the new score.
/// `start` launches the game (the app passes the same launcher as Play). `cancel` stops waiting.
pub fn run(game: &GameInstall, start: impl FnOnce() -> Result<()>, cancel: &AtomicBool, mut stage: impl FnMut(Stage)) -> Result<f64> {
    if !replay_file(game).is_file() {
        bail!("The benchmark recording is missing from the game folder. Verify the game files in Steam and try again.");
    }
    // SAFETY: plain COM/WinRT initialisation of this worker thread.
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
    }
    let labels = labels(game);
    let before = reg::read_dword(Hive::CurrentUser, GAME_KEY, SCORE_VALUE).ok().flatten();
    let stopped = || cancel.load(Ordering::Relaxed);

    if game_window().is_none() {
        stage(Stage::Starting);
        if crate::game::find_processes(EXE).is_empty() {
            start()?;
        }
        let t = Instant::now();
        while game_window().is_none() {
            if stopped() {
                bail!("Stopped.");
            }
            if t.elapsed() > Duration::from_secs(180) {
                bail!("The game did not open within 3 minutes.");
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    stage(Stage::Loading);

    // Walk the menus: main menu -> gear -> Options -> Graphics tab -> benchmark button.
    let t = Instant::now();
    let mut clicked_gear = 0u32;
    let mut on_graphics = false;
    loop {
        if stopped() {
            bail!("Stopped.");
        }
        if t.elapsed() > Duration::from_secs(360) {
            bail!("Could not find the benchmark button in the game's Options. Open Options > Graphics > Ranked Benchmark Test yourself; SenseiDE still records the score.");
        }
        let h = wait_window(cancel)?;
        let Some(shot) = capture(h) else {
            std::thread::sleep(Duration::from_secs(1));
            continue;
        };
        let lines = ocr(&shot)?;
        // A results box from an earlier run sits on top of everything: close it first.
        if let Some(ok) = find(&lines, &labels.ok) {
            click(h, ok.x, ok.y)?;
            std::thread::sleep(Duration::from_millis(1000));
            continue;
        }
        if let Some(b) = find(&lines, &labels.run) {
            stage(Stage::OpeningOptions);
            click(h, b.x, b.y)?;
            break;
        }
        if !on_graphics {
            if let Some(g) = find(&lines, &labels.graphics) {
                // The Options screen opens on the last tab used; the benchmark button is on Graphics.
                stage(Stage::OpeningOptions);
                click(h, g.x, g.y)?;
                on_graphics = true;
                std::thread::sleep(Duration::from_millis(1200));
                continue;
            }
        }
        if let Some(o) = find(&lines, &labels.options) {
            stage(Stage::OpeningOptions);
            click(h, o.x, o.y)?;
            std::thread::sleep(Duration::from_millis(2500));
            continue;
        }
        if let Some((x, y)) = find_gear(&shot) {
            if clicked_gear < 5 {
                stage(Stage::OpeningOptions);
                click(h, x, y)?;
                clicked_gear += 1;
                std::thread::sleep(Duration::from_millis(1200));
                continue;
            }
        }
        on_graphics = false;
        std::thread::sleep(Duration::from_secs(2));
    }

    // Wait for the new score: the game saves it to the registry, and also shows it in a
    // results box ("your score was 1252.7" + OK). The registry write does not always happen
    // right away, so the box is read too.
    stage(Stage::Running);
    let t = Instant::now();
    loop {
        if stopped() {
            bail!("Stopped waiting. If the benchmark finishes, its score shows here next time.");
        }
        let now = reg::read_dword(Hive::CurrentUser, GAME_KEY, SCORE_VALUE).ok().flatten();
        let from_reg = (now.is_some() && now != before).then(|| now.and_then(score_from_raw)).flatten();
        let screen = (t.elapsed() > Duration::from_secs(15)).then(game_window).flatten().and_then(|h| capture(h).and_then(|s| ocr(&s).ok()).map(|l| (h, l)));
        let from_box = screen.as_ref().and_then(|(_, l)| results_box(l, &labels.ok));
        if let Some(score) = from_box.map(|(s, _)| s).or(from_reg) {
            // Close the results box so the game is back on its Options screen.
            if let Some((h, ok)) = screen.as_ref().and_then(|(h, l)| find(l, &labels.ok).map(|ok| (*h, ok.clone()))) {
                let _ = click(h, ok.x, ok.y);
            } else {
                for _ in 0..8 {
                    std::thread::sleep(Duration::from_secs(1));
                    let Some(h) = game_window() else { break };
                    if let Some(ok) = capture(h).and_then(|s| ocr(&s).ok()).and_then(|l| find(&l, &labels.ok).cloned()) {
                        let _ = click(h, ok.x, ok.y);
                        break;
                    }
                }
            }
            return Ok(score);
        }
        if !game_alive() {
            std::thread::sleep(Duration::from_secs(5));
            if !game_alive() && reg::read_dword(Hive::CurrentUser, GAME_KEY, SCORE_VALUE).ok().flatten() == before {
                bail!("The game closed before the benchmark finished.");
            }
        }
        if t.elapsed() > Duration::from_secs(420) {
            bail!("No score after 7 minutes. If you pressed Esc the run was aborted; try again.");
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// The results box: an OK button and a line that is only the score ("1252.7").
fn results_box(lines: &[Line], ok: &[String]) -> Option<(f64, Line)> {
    find(lines, ok)?;
    lines.iter().find_map(|l| {
        let t = l.text.trim().replace(',', ".");
        let (int, frac) = t.split_once('.')?;
        let plausible = (2..=5).contains(&int.len()) && frac.len() == 1 && int.chars().chain(frac.chars()).all(|c| c.is_ascii_digit());
        plausible.then(|| t.parse::<f64>().ok().map(|v| (v, l.clone()))).flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_scale() {
        assert_eq!(score_from_raw(1238737), Some(1238.7));
        assert_eq!(score_from_raw(0x100019), Some(1048.6));
        assert_eq!(score_from_raw(u32::MAX), None);
    }

    #[test]
    fn fuzzy_labels() {
        assert!(same_text("Gråbhics", "Graphics"));
        assert!(same_text("OPTIONS", "Options"));
        assert!(same_text("Ranked Benchmark Test", "Ranked Benchmark Test"));
        assert!(!same_text("Options - Graphics", "Graphics"));
        assert!(!same_text("Audio", "Graphics"));
        assert!(same_text("OK", "OK"));
        assert!(same_text("0K", "OK"));
        assert!(!same_text("O", "OK"));
    }

    #[test]
    fn reads_results_box() {
        let l = |t: &str| Line { text: t.into(), x: 0, y: 0 };
        let ok = vec!["OK".to_string()];
        let lines = [l("Congratulations, your score was"), l("1252.7"), l("This means you can now play ranked"), l("0K")];
        assert_eq!(results_box(&lines, &ok).map(|r| r.0), Some(1252.7));
        assert!(results_box(&lines[..3], &ok).is_none(), "no OK button, no box");
        assert!(results_box(&[l("1920 1027"), l("OK")], &ok).is_none());
    }

    #[test]
    fn strings_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("s.txt");
        std::fs::write(&p, "4001 \"OK\"\nIDS_OPTIONS_RUN_BENCHMARK \"Ranked Benchmark Test\"\nX \"no\"\n").unwrap();
        let mut out = Vec::new();
        read_strings(&p, &["4001", "IDS_OPTIONS_RUN_BENCHMARK"], &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].1, "Ranked Benchmark Test");
    }
}
