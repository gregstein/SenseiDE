//! Live readings that are not part of the engine model: what slows the PC (sampled every 2 s
//! while the Slowdowns page is open, every 10 s otherwise so tracking keeps going) and the
//! ping to each AoE2 region (only while the Ping page is open).

use crate::app::SenseiApp;
use crate::model::Page;
use gpui::Context;
use sensei_core::ping::{Link, LinkSampler, Pinger, Series, REGIONS};
use sensei_core::usage::{AppUsage, Kind, Sampler, System, Tracker};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// CPU readings kept for the line on the Slowdowns page.
pub const CPU_KEEP: usize = 60;

pub struct Monitor {
    pub sys: System,
    pub apps: Vec<AppUsage>,
    pub tracker: Tracker,
    pub cpu_hist: VecDeque<f32>,
    /// App key waiting for the "Close it?" confirmation.
    pub confirm_close: Option<String>,
    /// Show every app instead of the top ones.
    pub show_all: bool,
    pub ping: Vec<Series>,
    pub ping_paused: bool,
    /// The network adapter in use and its traffic (read with each ping round).
    pub link: Option<Link>,
    /// At least one reading has arrived.
    pub ready: bool,
    sampler: Arc<Mutex<Sampler>>,
    pinger: Arc<Mutex<Pinger>>,
    links: Arc<Mutex<LinkSampler>>,
    last_sample: Option<Instant>,
    sampling: bool,
    pinging: bool,
    unsaved: u32,
}

impl Monitor {
    pub fn new(demo: bool) -> Self {
        let mut m = Monitor {
            sys: System::default(),
            apps: Vec::new(),
            tracker: if demo { Tracker::default() } else { Tracker::load() },
            cpu_hist: VecDeque::new(),
            confirm_close: None,
            show_all: false,
            ping: vec![Series::default(); REGIONS.len()],
            ping_paused: false,
            link: None,
            ready: false,
            sampler: Arc::new(Mutex::new(Sampler::new())),
            pinger: Arc::new(Mutex::new(Pinger::new())),
            links: Arc::new(Mutex::new(LinkSampler::default())),
            last_sample: None,
            sampling: false,
            pinging: false,
            unsaved: 0,
        };
        if demo {
            m.fill_demo(0);
        }
        m
    }

    fn push_cpu(&mut self, v: f32) {
        if self.cpu_hist.len() == CPU_KEEP {
            self.cpu_hist.pop_front();
        }
        self.cpu_hist.push_back(v);
    }

    /// Demo readings that move a little every tick.
    fn fill_demo(&mut self, tick: u32) {
        let w = |base: f32, amp: f32, phase: u32| base + amp * (((tick + phase) as f32) * 0.7).sin();
        let gb = 1_073_741_824u64;
        let a = |key: &str, name: &str, kind: Kind, n: u32, cpu: f32, ram_mb: u64, io_kb: u64, closable: bool| AppUsage {
            key: key.into(),
            name: name.into(),
            processes: n,
            cpu,
            ram: ram_mb * 1_048_576,
            io: io_kb * 1024,
            kind,
            closable,
        };
        self.apps = vec![
            a("chrome.exe", "Google Chrome", Kind::Browser, 31, w(14.0, 6.0, 0), 2900, 120, true),
            a("svc:wuauserv", "Windows Update", Kind::Service, 1, w(9.0, 4.0, 3), 210, 8200, false),
            a("onedrive.exe", "OneDrive", Kind::Sync, 1, w(4.0, 2.0, 5), 180, 6400, true),
            a("discord.exe", "Discord", Kind::Chat, 6, w(3.0, 1.5, 1), 620, 40, true),
            a("msmpeng.exe", "Microsoft Defender scan", Kind::Security, 1, w(5.0, 3.0, 2), 240, 3100, false),
            a("steamwebhelper.exe", "Steam web helper", Kind::Launcher, 7, w(1.2, 0.6, 4), 410, 0, false),
            a("epicgameslauncher.exe", "Epic Games Launcher", Kind::Launcher, 1, w(0.8, 0.4, 6), 330, 0, true),
            a("spotify.exe", "Spotify", Kind::App, 5, w(0.9, 0.4, 2), 290, 10, true),
        ];
        self.sys = System { cpu: w(41.0, 8.0, 0), ram_used: 11 * gb, ram_total: 16 * gb };
        if self.cpu_hist.is_empty() {
            for i in 0..CPU_KEEP as u32 {
                self.push_cpu(38.0 + 10.0 * ((i as f32) * 0.5).sin());
            }
        }
        self.push_cpu(self.sys.cpu);
        if self.tracker.apps.is_empty() {
            self.tracker.since = "2026-11-24T10:00:00+01:00".into();
            self.tracker.tracked_secs = 26.0 * 3600.0;
            let apps = self.apps.clone();
            self.tracker.update(&apps, 2.0);
            let rec = |t: &mut Tracker, k: &str, busy_min: f64, peak: f32, avg_cpu: f64, when: &str| {
                if let Some(r) = t.apps.get_mut(k) {
                    r.busy_secs = busy_min * 60.0;
                    r.seen_secs = 20.0 * 3600.0;
                    r.cpu_secs = avg_cpu * r.seen_secs;
                    r.peak_cpu = peak;
                    r.last_busy = when.into();
                }
            };
            rec(&mut self.tracker, "chrome.exe", 212.0, 64.0, 9.5, "2026-12-01T12:10:00+01:00");
            rec(&mut self.tracker, "svc:wuauserv", 48.0, 71.0, 2.1, "2026-11-30T21:42:00+01:00");
            rec(&mut self.tracker, "msmpeng.exe", 37.0, 88.0, 1.4, "2026-12-01T09:03:00+01:00");
            rec(&mut self.tracker, "onedrive.exe", 22.0, 35.0, 1.0, "2026-11-29T18:20:00+01:00");
            rec(&mut self.tracker, "discord.exe", 9.0, 22.0, 2.2, "2026-11-28T20:05:00+01:00");
        }
        // Pings: Europe close, the rest further away, one region a little jumpy.
        let base = [24.0, 31.0, 92.0, 158.0, 196.0, 171.0, 262.0, 139.0, 288.0];
        for (i, s) in self.ping.iter_mut().enumerate() {
            let jitter = if i == 1 { 9.0 } else { 2.5 };
            let v = base[i] + jitter * (((tick * 3 + i as u32 * 7) as f32) * 0.9).sin().abs();
            let lost = i == 4 && tick % 17 == 5;
            if s.samples.is_empty() {
                for k in 0..40u32 {
                    s.push(Some(base[i] + jitter * (((k * 3 + i as u32 * 7) as f32) * 0.9).sin().abs()));
                }
            }
            s.push((!lost).then_some(v));
        }
        self.link = Some(Link { name: "Wi-Fi".into(), wifi: true, down: if tick % 6 < 3 { 4_200_000 } else { 90_000 }, up: 40_000 });
        self.ready = true;
    }
}

impl SenseiApp {
    /// Starts the readings loop (once, at start-up).
    pub fn start_monitor(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut tick = 0u32;
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                tick = tick.wrapping_add(1);
                let alive = this.update(cx, |this, cx| this.monitor_tick(tick, cx)).is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    fn monitor_tick(&mut self, tick: u32, cx: &mut Context<Self>) {
        let on_usage = self.page == Page::Slowdowns;
        let on_ping = self.page == Page::Ping;
        // The lag check on the Ping page also needs fresh processor readings.
        let on_usage = on_usage || on_ping;
        if self.model.demo {
            if on_usage || on_ping {
                self.monitor.fill_demo(tick);
                cx.notify();
            }
            return;
        }
        // Usage: every 2 s on its page, every 10 s otherwise (tracking never stops).
        let due = self.monitor.last_sample.is_none_or(|t| t.elapsed() >= Duration::from_secs(if on_usage { 2 } else { 10 }));
        if due && !self.monitor.sampling {
            self.monitor.sampling = true;
            let sampler = self.monitor.sampler.clone();
            cx.spawn(async move |this, cx| {
                let got = cx.background_executor().spawn(async move { sampler.lock().map(|mut s| s.sample()).ok() }).await;
                let _ = this.update(cx, |this, cx| {
                    let m = &mut this.monitor;
                    m.sampling = false;
                    let Some((sys, apps)) = got else { return };
                    let now = Instant::now();
                    if let Some(prev) = m.last_sample {
                        m.tracker.update(&apps, now.duration_since(prev).as_secs_f64());
                        m.unsaved += 1;
                        m.push_cpu(sys.cpu);
                        m.ready = true;
                    }
                    m.last_sample = Some(now);
                    m.sys = sys;
                    m.apps = apps;
                    if m.unsaved >= 12 {
                        m.unsaved = 0;
                        let t = m.tracker.clone();
                        cx.background_executor().spawn(async move { t.save() }).detach();
                    }
                    if this.page == Page::Slowdowns {
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        if on_ping && !self.monitor.ping_paused && !self.monitor.pinging {
            self.monitor.pinging = true;
            let pinger = self.monitor.pinger.clone();
            let links = self.monitor.links.clone();
            cx.spawn(async move |this, cx| {
                let (got, link) = cx
                    .background_executor()
                    .spawn(async move { (pinger.lock().map(|mut p| p.round()).ok(), links.lock().ok().and_then(|mut l| l.sample())) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    let m = &mut this.monitor;
                    m.pinging = false;
                    m.link = link;
                    if let Some(v) = got {
                        for (s, x) in m.ping.iter_mut().zip(v) {
                            s.push(x);
                        }
                        m.ready = true;
                    }
                    if this.page == Page::Ping {
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    /// Saves the tracking record now (on close and after Reset).
    pub fn save_tracker(&self) {
        if !self.model.demo {
            let _ = self.monitor.tracker.save();
        }
    }
}
