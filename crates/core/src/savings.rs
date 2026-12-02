//! Rough savings per tweak, compared with the game's default settings, so the Boost page can
//! say what a set of tweaks is worth before you play.
//!
//! The frame cap, render scale, UHD sprites, anti-aliasing, particles and 3D water figures come
//! from A/B runs on build 101.103.57257 (docs/PERFORMANCE.md). Everything else is an estimate
//! of a small effect and is labelled as one. Shares are of what the game itself uses; they
//! vary with the PC, map and number of players.

use crate::tweaks::ids::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Saving {
    /// Share of the game's processor use saved, 0..1 (negative: it uses more).
    pub cpu: f32,
    /// Share of the game's graphics-card work saved, 0..1.
    pub gpu: f32,
    /// Memory saved, in MB.
    pub ram_mb: f32,
    /// Measured on a real PC (true) or estimated (false).
    pub measured: bool,
}

impl Saving {
    pub fn is_zero(&self) -> bool {
        self.cpu.abs() < 0.005 && self.gpu.abs() < 0.005 && self.ram_mb.abs() < 1.0
    }
}

const fn s(cpu: f32, gpu: f32, ram_mb: f32, measured: bool) -> Saving {
    Saving { cpu, gpu, ram_mb, measured }
}

/// The frame cap compared with the game's default of 120 fps.
///
/// Measured: with no cap (301) the game used 1.56 processor cores instead of 0.60 (2.6x) and
/// its graphics card work was 2.5x (the 120 cap cut it by 60%). Everything between is an
/// estimate: below 120 only the drawing part shrinks with the frame rate (about 70% of the
/// processor time and 90% of the graphics work; the simulation keeps running at its own pace),
/// and caps between 120 and no cap are placed on a straight line towards the measured point.
fn frame_cap(fps: i64) -> Saving {
    const UNCAPPED_CPU: f32 = 1.56 / 0.60 - 1.0; // +160%
    const UNCAPPED_GPU: f32 = 1.0 / 0.40 - 1.0; // +150%
    if fps >= 301 {
        return Saving { cpu: -UNCAPPED_CPU, gpu: -UNCAPPED_GPU, ram_mb: 0.0, measured: true };
    }
    let f = fps.clamp(15, 300) as f32;
    if f <= 120.0 {
        let r = 1.0 - f / 120.0;
        Saving { cpu: r * 0.7, gpu: r * 0.9, ram_mb: 0.0, measured: f == 120.0 }
    } else {
        let k = (f - 120.0) / (301.0 - 120.0);
        Saving { cpu: -UNCAPPED_CPU * k, gpu: -UNCAPPED_GPU * k, ram_mb: 0.0, measured: false }
    }
}

/// What this tweak saves at `value` (sliders) compared with the game's defaults.
pub fn estimate(id: &str, value: Option<i64>) -> Saving {
    match id {
        FPS_CAP => frame_cap(value.unwrap_or(120)),
        RENDER_SCALE => {
            let v = value.unwrap_or(100).clamp(25, 100) as f32;
            // -22% GPU at 50%, -12% at 70%.
            Saving { cpu: 0.0, gpu: (100.0 - v) * 0.0044, ram_mb: (100.0 - v) * 2.0, measured: true }
        }
        STANDARD_SPRITES => s(0.03, 0.05, 2000.0, true),
        ANTIALIAS_OFF => s(0.0, 0.18, 0.0, true),
        PARTICLES_OFF => s(0.02, 0.09, 40.0, true),
        WATER_3D_OFF => s(0.0, 0.05, 0.0, true),
        POSTFX_OFF => s(0.0, 0.08, 30.0, false),
        BEACH_WAVES_OFF => s(0.0, 0.01, 0.0, false),
        BLOOD_OFF => s(0.0, 0.005, 0.0, false),
        GLOW_OFF => s(0.0, 0.01, 0.0, false),
        FOG_BORDER_OFF => s(0.0, 0.01, 0.0, false),
        UI_AA_OFF => s(0.0, 0.03, 0.0, false),
        SHORT_TREES => s(0.0, 0.03, 0.0, false),
        BATTLE_EFFECTS_OFF => s(0.02, 0.05, 20.0, false),
        FULLSCREEN | FSO_OFF => s(0.01, 0.02, 0.0, false),
        GAME_DVR_OFF => s(0.02, 0.03, 0.0, false),
        STEAM_OVERLAY_OFF => s(0.01, 0.01, 100.0, false),
        GAMEBAR_OFF => s(0.0, 0.0, 50.0, false),
        MENU_NEWS_OFF => s(0.0, 0.0, 20.0, false),
        _ => Saving::default(),
    }
}

/// Several savings together: shares compound (two 10% cuts make 19%), memory adds up.
pub fn combine<I: IntoIterator<Item = Saving>>(it: I) -> Saving {
    let (mut keep_cpu, mut keep_gpu, mut ram, mut measured) = (1.0f32, 1.0f32, 0.0f32, true);
    let mut any = false;
    for x in it {
        if x.is_zero() {
            continue;
        }
        any = true;
        keep_cpu *= 1.0 - x.cpu;
        keep_gpu *= 1.0 - x.gpu.min(0.95);
        ram += x.ram_mb;
        measured &= x.measured;
    }
    Saving { cpu: 1.0 - keep_cpu, gpu: 1.0 - keep_gpu, ram_mb: ram, measured: measured && any }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_cap_matches_measurements() {
        assert!(estimate(FPS_CAP, Some(120)).is_zero(), "the game's default saves nothing");
        let at60 = estimate(FPS_CAP, Some(60));
        assert!((0.3..0.4).contains(&at60.cpu) && (0.4..0.5).contains(&at60.gpu), "{at60:?}");
        // No cap vs 120 measured 1.56 vs 0.60 cores and 2.5x the graphics work, nothing more.
        let none = estimate(FPS_CAP, Some(301));
        assert!((none.cpu + 1.6).abs() < 0.01 && (none.gpu + 1.5).abs() < 0.01 && none.measured, "{none:?}");
        let at200 = estimate(FPS_CAP, Some(200));
        assert!(at200.cpu < 0.0 && at200.cpu > none.cpu);
        // Never more than the whole frame-drawing cost.
        assert!(estimate(FPS_CAP, Some(15)).gpu < 0.95);
    }

    #[test]
    fn render_scale_and_sprites() {
        assert!((estimate(RENDER_SCALE, Some(50)).gpu - 0.22).abs() < 0.01);
        assert!(estimate(RENDER_SCALE, Some(100)).is_zero());
        assert_eq!(estimate(STANDARD_SPRITES, None).ram_mb, 2000.0);
    }

    #[test]
    fn combining() {
        let c = combine([s(0.1, 0.1, 100.0, true), s(0.1, 0.0, 50.0, false), Saving::default()]);
        assert!((c.cpu - 0.19).abs() < 1e-4);
        assert_eq!(c.ram_mb, 150.0);
        assert!(!c.measured);
        assert!(combine([]).is_zero());
    }

    #[test]
    fn every_tweak_has_a_known_id() {
        for t in crate::tweaks::all() {
            let _ = estimate(t.info().id, t.info().range.map(|r| r.3));
        }
    }
}
