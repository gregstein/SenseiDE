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
