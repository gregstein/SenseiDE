//! Live ping to the regions AoE2 hosts its multiplayer servers in.
//!
//! The game's own servers run in Microsoft Azure regions (West Europe, UK West, East US, ...)
//! and are only listed to signed-in players, so each region is measured against a public
//! Microsoft endpoint in the same Azure region. One measurement is the time a TCP connection
//! takes to open (one network round trip), which follows the same route as game traffic to
//! that data centre. Windows needs no administrator rights for this.

use std::collections::VecDeque;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub struct Region {
    /// Azure region id, as the game names it in lobbies ("westeurope").
    pub id: &'static str,
    pub name: &'static str,
    pub place: &'static str,
    host: &'static str,
}

const fn r(id: &'static str, name: &'static str, place: &'static str, host: &'static str) -> Region {
    Region { id, name, place, host }
}

/// The regions offered in the game's server list.
pub const REGIONS: &[Region] = &[
    r("westeurope", "West Europe", "Netherlands", "westeurope.api.cognitive.microsoft.com"),
    r("ukwest", "UK West", "Cardiff", "ukwest.api.cognitive.microsoft.com"),
    r("eastus", "East US", "Virginia", "eastus.api.cognitive.microsoft.com"),
    r("westus2", "West US 2", "Washington", "westus2.api.cognitive.microsoft.com"),
    r("brazilsouth", "Brazil South", "São Paulo", "brazilsouth.api.cognitive.microsoft.com"),
    r("southeastasia", "Southeast Asia", "Singapore", "southeastasia.api.cognitive.microsoft.com"),
    r("koreacentral", "Korea Central", "Seoul", "koreacentral.api.cognitive.microsoft.com"),
    r("centralindia", "Central India", "Pune", "centralindia.api.cognitive.microsoft.com"),
    r("australiaeast", "Australia", "Sydney", "australiaeast.api.cognitive.microsoft.com"),
];

/// Readings kept per region (one every two seconds: two minutes).
pub const KEEP: usize = 60;
const TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, Default)]
pub struct Series {
    /// Newest last; None is a lost reading.
    pub samples: VecDeque<Option<f32>>,
}

impl Series {
    pub fn push(&mut self, v: Option<f32>) {
        if self.samples.len() == KEEP {
            self.samples.pop_front();
        }
        self.samples.push_back(v);
    }

    fn ok(&self) -> impl Iterator<Item = f32> + '_ {
        self.samples.iter().flatten().copied()
    }

    pub fn last(&self) -> Option<f32> {
        self.samples.back().copied().flatten()
    }

    pub fn avg(&self) -> Option<f32> {
        let (s, n) = self.ok().fold((0.0, 0), |(s, n), v| (s + v, n + 1));
        (n > 0).then(|| s / n as f32)
    }

    pub fn min(&self) -> Option<f32> {
        self.ok().reduce(f32::min)
    }

    /// Average change between consecutive readings (what players feel as "jumpy" ping).
    pub fn jitter(&self) -> Option<f32> {
        let v: Vec<f32> = self.ok().collect();
        (v.len() >= 2).then(|| v.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / (v.len() - 1) as f32)
    }

    /// Share of lost readings, 0-100.
    pub fn loss(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        self.samples.iter().filter(|s| s.is_none()).count() as f32 * 100.0 / self.samples.len() as f32
    }
}

/// Resolves each region once and measures them all in parallel.
pub struct Pinger {
    addrs: Vec<Option<SocketAddr>>,
}

impl Default for Pinger {
    fn default() -> Self {
        Self::new()
    }
}

impl Pinger {
    pub fn new() -> Self {
        Pinger { addrs: vec![None; REGIONS.len()] }
    }

    /// One reading per region, in [`REGIONS`] order (milliseconds, None when it failed).
    pub fn round(&mut self) -> Vec<Option<f32>> {
        for (i, a) in self.addrs.iter_mut().enumerate() {
            if a.is_none() {
                *a = (REGIONS[i].host, 443).to_socket_addrs().ok().and_then(|mut it| it.find(|a| a.is_ipv4()));
            }
        }
        let addrs = self.addrs.clone();
        let out: Vec<Option<f32>> = std::thread::scope(|s| {
            let hs: Vec<_> = addrs.iter().map(|a| s.spawn(move || a.and_then(probe))).collect();
            hs.into_iter().map(|h| h.join().ok().flatten()).collect()
        });
        // A region that keeps failing may have moved: look it up again next time.
        for (a, v) in self.addrs.iter_mut().zip(&out) {
            if v.is_none() {
                *a = None;
            }
        }
        out
    }
}

/// Time for a TCP connection to open, in milliseconds.
pub fn probe(addr: SocketAddr) -> Option<f32> {
    let t = Instant::now();
    let s = TcpStream::connect_timeout(&addr, TIMEOUT).ok()?;
    let ms = t.elapsed().as_secs_f32() * 1000.0;
    drop(s);
    Some(ms)
}

/// How the ping feels in AoE2.
pub fn verdict(ms: f32) -> &'static str {
    match ms as u32 {
        0..=79 => "Great",
        80..=149 => "Good",
        150..=249 => "Playable",
        _ => "Laggy",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_stats() {
        let mut s = Series::default();
        for v in [Some(50.0), Some(60.0), None, Some(40.0)] {
            s.push(v);
        }
        assert_eq!(s.last(), Some(40.0));
        assert_eq!(s.avg(), Some(50.0));
        assert_eq!(s.min(), Some(40.0));
        assert_eq!(s.jitter(), Some(15.0));
        assert_eq!(s.loss(), 25.0);
        for _ in 0..100 {
            s.push(Some(1.0));
        }
        assert_eq!(s.samples.len(), KEEP);
    }

    #[test]
    fn verdicts() {
        assert_eq!(verdict(30.0), "Great");
        assert_eq!(verdict(200.0), "Playable");
        assert_eq!(verdict(400.0), "Laggy");
    }

    #[test]
    #[ignore = "needs the internet"]
    fn live_round() {
        let v = Pinger::new().round();
        assert!(v.iter().any(|x| x.is_some()));
    }
}

// ---- The connection itself ---------------------------------------------------------------------

/// The network adapter in use and how much it is moving.
#[derive(Clone, Debug, Default)]
pub struct Link {
    /// "Wi-Fi", "Ethernet" (the adapter's name in Windows).
    pub name: String,
    pub wifi: bool,
    /// Bytes per second, since the previous reading.
    pub down: u64,
    pub up: u64,
}

const IF_TYPE_ETHERNET: u32 = 6;
const IF_TYPE_WIFI: u32 = 71;

/// Reads adapter counters; each reading reports traffic since the previous one.
#[derive(Default)]
pub struct LinkSampler {
    prev: Option<(Instant, u64, u64)>,
}

impl LinkSampler {
    pub fn sample(&mut self) -> Option<Link> {
        use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
        let mut best: Option<(String, bool, u64)> = None;
        let (mut rx, mut tx) = (0u64, 0u64);
        unsafe {
            let mut t: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
            if GetIfTable2(&mut t) != 0 || t.is_null() {
                return None;
            }
            let n = (*t).NumEntries as usize;
            let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), n);
            for r in rows {
                let hardware = r.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
                let up = r.OperStatus == 1;
                if !hardware || !up || !(r.Type == IF_TYPE_ETHERNET || r.Type == IF_TYPE_WIFI) {
                    continue;
                }
                rx += r.InOctets;
                tx += r.OutOctets;
                let total = r.InOctets + r.OutOctets;
                if best.as_ref().is_none_or(|b| total > b.2) {
                    let end = r.Alias.iter().position(|&c| c == 0).unwrap_or(r.Alias.len());
                    best = Some((String::from_utf16_lossy(&r.Alias[..end]), r.Type == IF_TYPE_WIFI, total));
                }
            }
            FreeMibTable(t as *const _);
        }
        let (name, wifi, _) = best?;
        let now = Instant::now();
        let (down, up) = match self.prev {
            Some((t, prx, ptx)) => {
                let dt = now.duration_since(t).as_secs_f64().max(0.1);
                ((rx.saturating_sub(prx) as f64 / dt) as u64, (tx.saturating_sub(ptx) as f64 / dt) as u64)
            }
            None => (0, 0),
        };
        self.prev = Some((now, rx, tx));
        Some(Link { name, wifi, down, up })
    }
}

// ---- "Will I lag?" -----------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Good,
    Warn,
    Bad,
}

/// One reason in the lag check, with what to do about it.
#[derive(Clone, Debug)]
pub struct Check {
    pub level: Level,
    pub title: &'static str,
    pub detail: String,
}

/// What the lag check looks at.
#[derive(Clone, Debug, Default)]
pub struct LagInput {
    /// Best region: name, average ping, jitter, loss %.
    pub region: Option<(&'static str, f32, f32, f32)>,
    pub link: Option<Link>,
    /// Whole-PC processor use (0-100) and free memory in bytes (0 = unknown).
    pub cpu: f32,
    pub ram_free: u64,
    /// The busiest app, if one is using a lot.
    pub busy_app: Option<String>,
    /// Every region failed every time (offline, or a firewall blocks SenseiDE).
    pub no_answer: bool,
    /// The game is running, so the processor reading includes it.
    pub game_running: bool,
}

/// AoE2 runs every player's commands in step: a late or jumpy connection delays your units
/// (and everyone's), and a PC that cannot keep up slows the whole game down.
pub fn lag_check(i: &LagInput) -> (Level, Vec<Check>) {
    let mut v = Vec::new();
    match i.region {
        Some((name, ping, jitter, loss)) => {
            let level = if ping >= 250.0 { Level::Bad } else if ping >= 150.0 { Level::Warn } else { Level::Good };
            let detail = match level {
                Level::Good => format!("{ping:.0} ms to {name}: your commands arrive on time."),
                Level::Warn => format!("{ping:.0} ms to {name}: units react a little late. Play on {name} when you can and avoid lobbies far from you."),
                Level::Bad => format!("{ping:.0} ms to {name}: units will react late. Even your nearest region is far away; play with people near you."),
            };
            v.push(Check { level, title: "Ping", detail });
            let level = if jitter > 40.0 { Level::Bad } else if jitter > 20.0 { Level::Warn } else { Level::Good };
            v.push(Check {
                level,
                title: "Stability",
                detail: if level == Level::Good {
                    format!("Ping changes by {jitter:.0} ms between readings: steady.")
                } else {
                    format!("Ping jumps by {jitter:.0} ms between readings, which feels like stutter in game. Use a network cable and stop downloads and streams.")
                },
            });
            let level = if loss >= 5.0 { Level::Bad } else if loss > 1.0 { Level::Warn } else { Level::Good };
            v.push(Check {
                level,
                title: "Lost packets",
                detail: if level == Level::Good {
                    "No measurable loss.".into()
                } else {
                    format!("{loss:.0}% of readings got no answer. Lost packets make the game pause and catch up. Restart your router, or use a cable instead of Wi-Fi.")
                },
            });
        }
        None if i.no_answer => v.push(Check {
            level: Level::Bad,
            title: "Ping",
            detail: "No region answers. Check that you are online; if you are, a firewall or antivirus is blocking SenseiDE from the internet. Allow it there to measure ping.".into(),
        }),
        None => v.push(Check { level: Level::Warn, title: "Ping", detail: "No readings yet. If none arrive, check that you are online.".into() }),
    }
    if let Some(l) = &i.link {
        if l.wifi {
            v.push(Check {
                level: Level::Warn,
                title: "Wi-Fi",
                detail: format!(
                    "You are on Wi-Fi{}. Fine for most games, but it adds sudden spikes; a network cable removes them.",
                    if l.name.eq_ignore_ascii_case("wi-fi") || l.name.is_empty() { String::new() } else { format!(" ({})", l.name) }
                ),
            });
        } else {
            v.push(Check { level: Level::Good, title: "Connection", detail: format!("Cable ({}): the steadiest kind of connection.", l.name) });
        }
        let mbit = |b: u64| b as f64 * 8.0 / 1_000_000.0;
        let busy = l.down >= 2_500_000 || l.up >= 250_000;
        v.push(Check {
            level: if busy { Level::Warn } else { Level::Good },
            title: "Other traffic",
            detail: if busy {
                format!(
                    "Something is using your connection right now ({:.1} Mbit/s down, {:.1} Mbit/s up): downloads, updates, streams or cloud sync. Pause them before a game; uploads hurt most.",
                    mbit(l.down),
                    mbit(l.up)
                )
            } else {
                "Your connection is quiet: nothing big is downloading or uploading.".into()
            },
        });
    }
    let gb = i.ram_free as f64 / 1_073_741_824.0;
    let low_ram = i.ram_free > 0 && gb < 3.0;
    if i.game_running {
        v.push(Check {
            level: Level::Good,
            title: "Your PC",
            detail: "The game is running, so the processor reading includes it. Check here before your next game for a fair reading.".into(),
        });
        let worst = v.iter().map(|c| c.level).max().unwrap_or(Level::Good);
        return (worst, v);
    }
    let level = if i.cpu >= 70.0 { Level::Bad } else if i.cpu >= 40.0 || low_ram { Level::Warn } else { Level::Good };
    let mut detail = if i.cpu >= 40.0 {
        let who = i.busy_app.as_ref().map(|a| format!(" {a} uses the most.")).unwrap_or_default();
        format!("Your processor is {:.0}% busy before the game even starts.{who} A PC that cannot keep up slows the whole game for everyone. Close what you do not need (see Slowdowns).", i.cpu)
    } else {
        format!("Your processor is {:.0}% busy: enough room for the game.", i.cpu)
    };
    if low_ram {
        detail.push_str(&format!(" Only {gb:.1} GB of memory is free: under 3 GB the game loads low-detail graphics by itself, and big games can stutter."));
    }
    v.push(Check { level, title: "Your PC", detail });
    let worst = v.iter().map(|c| c.level).max().unwrap_or(Level::Good);
    (worst, v)
}

#[cfg(test)]
mod lag_tests {
    use super::*;

    #[test]
    fn verdicts() {
        let cable = Some(Link { name: "Ethernet".into(), wifi: false, down: 0, up: 0 });
        let good = LagInput { region: Some(("West Europe", 30.0, 3.0, 0.0)), link: cable, cpu: 10.0, ram_free: 8 << 30, ..Default::default() };
        assert_eq!(lag_check(&good).0, Level::Good);
        let wifi = LagInput { link: Some(Link { name: "Wi-Fi".into(), wifi: true, down: 0, up: 0 }), ..good.clone() };
        assert_eq!(lag_check(&wifi).0, Level::Warn);
        let far = LagInput { region: Some(("East US", 280.0, 3.0, 0.0)), ..good.clone() };
        assert_eq!(lag_check(&far).0, Level::Bad);
        let lossy = LagInput { region: Some(("West Europe", 30.0, 3.0, 8.0)), ..good.clone() };
        assert_eq!(lag_check(&lossy).0, Level::Bad);
        let low_ram = LagInput { ram_free: 2 << 30, ..good };
        let (l, checks) = lag_check(&low_ram);
        assert_eq!(l, Level::Warn);
        assert!(checks.last().unwrap().detail.contains("low-detail"));
        let offline = LagInput { region: None, no_answer: true, ..Default::default() };
        assert_eq!(lag_check(&offline).0, Level::Bad);
        let playing = LagInput { cpu: 95.0, game_running: true, region: Some(("West Europe", 30.0, 3.0, 0.0)), ..Default::default() };
        assert_eq!(lag_check(&playing).0, Level::Good);
    }

    #[test]
    fn reads_an_adapter() {
        let mut s = LinkSampler::default();
        // A PC without an active adapter returns None; both are fine, it must not crash.
        let _ = s.sample();
        let _ = s.sample();
    }
}
