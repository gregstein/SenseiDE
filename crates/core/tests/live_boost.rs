//! Live check of every Boost tweak on this PC: turn it on, check its state, undo it, and check
//! that every registry value and file it touched is exactly as before. Uses a throwaway undo
//! log, so the real one is not touched. Run with the game closed:
//!   cargo test -p sensei-core --release --test live_boost -- --ignored --nocapture

use sensei_core::journal::{Journal, Saved};
use sensei_core::tweaks::ids;
use sensei_core::{reg, tweaks, util, GameInstall, TweakState};

/// Tweaks kept in SenseiDE's settings.json (the "while playing" ones). With a throwaway undo
/// log they write a throwaway settings file, so they are judged by that file.
const SETTINGS_TWEAKS: [&str; 5] = [ids::POWER_SESSION, ids::CALM_BACKGROUND, ids::FREE_RAM, ids::QUIET_NOTIFICATIONS, ids::FASTER_START];

fn settings_json(root: &std::path::Path) -> serde_json::Value {
    std::fs::read(root.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn current_reg(hive: &str, key: &str, name: &str) -> Option<sensei_core::journal::RegData> {
    reg::read(reg::Hive::parse(hive).unwrap(), key, name).ok().flatten()
}

/// Every recorded original is back in place. Returns what is not.
fn check_restored(saved: &[Saved]) -> Vec<String> {
    let mut bad = Vec::new();
    for s in saved {
        match s {
            Saved::Reg { hive, key, name, original } => {
                let now = current_reg(hive, key, name);
                if &now != original {
                    bad.push(format!("{hive}\\{key}\\{name}: {now:?}, expected {original:?}"));
                }
            }
            Saved::File { path, backup: Some(_), sha256: Some(sha) } => {
                if util::sha256_file(path).ok().as_ref() != Some(sha) {
                    bad.push(format!("{} differs from its original", path.display()));
                }
            }
            Saved::File { path, backup: None, .. } => {
                if path.exists() {
                    bad.push(format!("{} should not exist", path.display()));
                }
            }
            _ => {}
        }
    }
    bad
}

fn is_on(s: &TweakState) -> bool {
    matches!(s, TweakState::On | TweakState::Value(_) | TweakState::Partial(_))
}

#[test]
#[ignore]
fn every_tweak_round_trips() {
    assert!(!GameInstall::is_running(), "close the game first");
    let game = GameInstall::detect(None).expect("game not found");
    let tmp = tempfile::tempdir().unwrap();
    let real = util::app_dir().unwrap();
    if real.join("settings.json").is_file() {
        std::fs::copy(real.join("settings.json"), tmp.path().join("settings.json")).unwrap();
    }
    let mut j = Journal::open(Some(tmp.path().to_path_buf())).unwrap();
    let (mut ok, mut failed, mut skipped) = (Vec::new(), Vec::new(), Vec::new());

    for t in tweaks::all() {
        let info = t.info();
        let id = info.id;
        let before = t.state(&game);
        if let TweakState::Unavailable(r) = &before {
            skipped.push(format!("{id}: unavailable here ({r})"));
            continue;
        }
        if info.needs_admin {
            skipped.push(format!("{id}: needs administrator rights (not tested, no UAC)"));
            continue;
        }
        // Value to set: sliders go to their recommended value, or to the minimum when they
        // already sit there, so the value really changes.
        if SETTINGS_TWEAKS.contains(&id) {
            let s0 = settings_json(tmp.path());
            let r = t.apply(&game, &mut j, None).and_then(|_| {
                let s1 = settings_json(tmp.path());
                t.revert(&game, &mut j)?;
                Ok(s1)
            });
            let s2 = settings_json(tmp.path());
            match r {
                Err(e) => failed.push(format!("{id}: {e:#}")),
                Ok(s1) if s1 == s0 && !is_on(&before) => failed.push(format!("{id}: turning it on changed nothing in settings")),
                Ok(_) if s2 != s0 => failed.push(format!("{id}: undo did not restore the settings")),
                Ok(_) => ok.push(format!("{id}: settings switched on, then back exactly")),
            }
            continue;
        }
        let value = info.range.map(|(min, _max, _step, rec)| if before == TweakState::Value(rec) { min } else { rec });
        if let Err(e) = t.apply(&game, &mut j, value) {
            if format!("{e:#}").contains("Close Steam") {
                skipped.push(format!("{id}: needs Steam closed ({e:#})"));
                continue;
            }
            failed.push(format!("{id}: apply failed: {e:#}"));
            let _ = t.revert(&game, &mut j);
            continue;
        }
        let during = t.state(&game);
        let applied_ok = match value {
            Some(v) => during == TweakState::Value(v),
            None => is_on(&during),
        };
        let saved = j.entry(id).map(|e| e.saved.clone()).unwrap_or_default();
        if let Err(e) = t.revert(&game, &mut j) {
            failed.push(format!("{id}: undo failed: {e:#}"));
            continue;
        }
        let after = t.state(&game);
        let leftovers = check_restored(&saved);
        let what = if saved.is_empty() { "nothing recorded".to_string() } else { format!("{} item(s) recorded", saved.len()) };
        if !applied_ok {
            failed.push(format!("{id}: after apply the state is {during:?} (wanted {:?})", value.map(TweakState::Value).unwrap_or(TweakState::On)));
        } else if after != before {
            failed.push(format!("{id}: after undo the state is {after:?}, before it was {before:?}"));
        } else if !leftovers.is_empty() {
            failed.push(format!("{id}: undo left changes: {}", leftovers.join("; ")));
        } else {
            let pre = if is_on(&before) && value.is_none() { " (was already on outside SenseiDE: on stays on)" } else { "" };
            ok.push(format!("{id}: {before:?} -> {during:?} -> {after:?}, {what}{pre}"));
        }
    }

    println!("\n== OK ({})", ok.len());
    for l in &ok {
        println!("  {l}");
    }
    println!("== SKIPPED ({})", skipped.len());
    for l in &skipped {
        println!("  {l}");
    }
    println!("== FAILED ({})", failed.len());
    for l in &failed {
        println!("  {l}");
    }
    assert!(failed.is_empty());
}
