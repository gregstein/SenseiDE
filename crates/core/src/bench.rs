//! Benchmark: runs the game's built-in `RUN_PERFORMANCE_TRACKER` on a replay and reads its
//! frame-time output. Types only for now; the tracker's output format is still being worked out.

use crate::GameInstall;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BenchConfig {
    /// The .aoe2record to play back (an 8-player game is the reference).
    pub replay: PathBuf,
    /// Extra launch switches for this run (validated against `launch::SWITCHES`).
    pub switches: Vec<String>,
    /// Stop after this much game time (None = whole replay).
    pub duration: Option<Duration>,
    /// Label for the report, e.g. "before" / "after".
    pub label: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct BenchResult {
    pub label: String,
    /// Game build the run was made on.
    pub build: String,
    pub frames: u64,
    pub avg_fps: f64,
    pub avg_frame_ms: f64,
    pub p95_frame_ms: f64,
    pub p99_frame_ms: f64,
    pub max_frame_ms: f64,
    pub avg_update_ms: f64,
    pub p99_update_ms: f64,
    pub avg_render_ms: f64,
    /// Raw output files the numbers came from.
    pub logs: Vec<PathBuf>,
}

impl BenchResult {
    /// Percent change of average frame time from `before` to `self` (negative = faster).
    pub fn frame_time_change(&self, before: &BenchResult) -> Option<f64> {
        (before.avg_frame_ms > 0.0).then(|| (self.avg_frame_ms - before.avg_frame_ms) / before.avg_frame_ms * 100.0)
    }
}

pub fn run(_game: &GameInstall, _config: &BenchConfig) -> anyhow::Result<BenchResult> {
    anyhow::bail!("Benchmark is not implemented yet: the performance tracker's output format is still being mapped.")
}
