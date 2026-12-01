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

/// Processor use of the game at a frame cap, in cores, fitted to the measurements: about
/// a straight line through the two measured points: 0.60 core at the default 120 fps and
/// 1.56 cores uncapped (about 330 fps on the test PC). Drawing frames is most of the cost.
fn cpu_cores_at(fps: i64) -> f32 {
    let fps = if fps >= 301 { 330 } else { fps.clamp(15, 300) } as f32;
    0.05 + 0.55 * fps / 120.0
}

/// What this tweak saves at `value` (sliders) compared with the game's defaults.
pub fn estimate(id: &str, value: Option<i64>) -> Saving {
    match id {
        FPS_CAP => {
            let v = value.unwrap_or(120);
            let base = cpu_cores_at(120);
            let share = 1.0 - cpu_cores_at(v) / base;
            // The graphics card follows the frame rate even more closely (-60% at 120 vs uncapped).
            Saving { cpu: share, gpu: share * 1.1, ram_mb: 0.0, measured: true }
        }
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
        assert!((0.4..0.5).contains(&at60.cpu), "{at60:?}");
        assert!(estimate(FPS_CAP, Some(301)).cpu < -0.5, "no cap costs more");
        // Uncapped vs 120 measured 1.56 vs 0.60 cores.
        assert!((cpu_cores_at(301) - 1.56).abs() < 0.1);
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
