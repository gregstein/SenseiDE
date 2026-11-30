//! Particle atlases (resources\_common\particles\textures\atlases\*.json). An atlas emptied to
//! 0 bytes is skipped by the game, so that effect is not drawn. Purely visual.
//!
//! Each disabled atlas is a journal entry `effects/<file>` whose backup is stored under the game
//! build it came from. After a game update, backups from the old build are discarded instead of
//! restored (Steam may have shipped a new version of the file); an atlas that is still empty then
//! needs Steam's "Verify integrity of game files".

use crate::{util, GameInstall, Journal};
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};

pub const TWEAK_PREFIX: &str = "effects/";
pub const ATLAS_REL: &str = r"resources\_common\particles\textures\atlases";

#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    /// File name, e.g. "impact_dust.json" (the id the UI passes back).
    pub file: String,
    /// "Impact dust".
    pub name: String,
    pub size: u64,
    /// 0 bytes on disk.
    pub disabled: bool,
    /// SenseiDE holds a backup for this game build (so it can be turned back on).
    pub has_backup: bool,
}

pub fn atlas_dir(game: &GameInstall) -> PathBuf {
    game.dir.join(ATLAS_REL)
}

pub fn tweak_id(file: &str) -> String {
    format!("{TWEAK_PREFIX}{}", file.to_ascii_lowercase())
}

/// "impact_trebuchet_fire_atlas.json" -> "Impact trebuchet fire"
pub fn nice_name(file: &str) -> String {
    let stem = file.strip_suffix(".json").unwrap_or(file);
    let stem = stem.strip_suffix("_atlas").unwrap_or(stem);
    let words: Vec<String> = stem.split(['_', '-']).filter(|w| !w.is_empty()).map(|w| w.to_string()).collect();
    let mut s = words.join(" ");
    if let Some(f) = s.get(..1) {
        s = f.to_uppercase() + &s[1..];
    }
    s
}

/// Drop journal entries for atlases backed up under another game build.
pub fn prune_stale(game: &GameInstall, journal: &mut Journal) -> Result<usize> {
    let stale: Vec<String> = journal
        .entries
        .iter()
        .filter(|e| e.tweak.starts_with(TWEAK_PREFIX) && e.build != game.build)
        .map(|e| e.tweak.clone())
        .collect();
    for id in &stale {
        journal.forget(id)?;
    }
    Ok(stale.len())
}

/// All atlases, sorted by name. Discards stale backups first.
pub fn list(game: &GameInstall, journal: &mut Journal) -> Result<Vec<Effect>> {
    prune_stale(game, journal)?;
    let dir = atlas_dir(game);
    if !dir.is_dir() {
        bail!("Particle folder not found: {}", dir.display());
    }
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir)? {
        let e = e?;
        let file = e.file_name().to_string_lossy().into_owned();
        if !file.to_ascii_lowercase().ends_with(".json") || !e.file_type()?.is_file() {
            continue;
        }
        let size = e.metadata()?.len();
        out.push(Effect { name: nice_name(&file), has_backup: journal.has(&tweak_id(&file)), disabled: size == 0, size, file });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

fn atlas_path(game: &GameInstall, file: &str) -> Result<PathBuf> {
    let ok = !file.is_empty()
        && Path::new(file).file_name().is_some_and(|n| n == file)
        && file.to_ascii_lowercase().ends_with(".json");
    if !ok {
        bail!("not an atlas file name: {file}");
    }
    let p = atlas_dir(game).join(file);
    if !p.is_file() {
        bail!("{file} not found");
    }
    Ok(p)
}

/// Empty these atlases (backing each original up first).
pub fn disable(game: &GameInstall, journal: &mut Journal, names: &[String]) -> Result<()> {
    game.ensure_closed()?;
    prune_stale(game, journal)?;
    let paths: Vec<(String, PathBuf)> = names.iter().map(|n| Ok((n.clone(), atlas_path(game, n)?))).collect::<Result<_>>()?;
    for (name, p) in paths {
        if std::fs::metadata(&p)?.len() == 0 {
            continue; // already off
        }
        let id = tweak_id(&name);
        journal.remember_file(&id, &game.build, &p)?;
        util::write_atomic(&p, b"")?;
    }
    Ok(())
}

/// Put these atlases back from backups made on this game build.
pub fn restore(game: &GameInstall, journal: &mut Journal, names: &[String]) -> Result<()> {
    game.ensure_closed()?;
    prune_stale(game, journal)?;
    let mut missing = Vec::new();
    for name in names {
        let id = tweak_id(name);
        let p = atlas_dir(game).join(name);
        let empty = std::fs::metadata(&p).map(|m| m.len() == 0).unwrap_or(false);
        if !journal.has(&id) {
            if empty {
                missing.push(name.clone());
            }
            continue;
        }
        if !empty {
            journal.forget(&id)?; // Steam (or someone) already put a file back
            continue;
        }
        journal.restore(&id)?;
    }
    if !missing.is_empty() {
        bail!(
            "No backup from this game version for: {}. Use Steam > Age of Empires II: DE > Properties > Installed Files > Verify integrity of game files.",
            missing.join(", ")
        );
    }
    Ok(())
}

/// Restore every atlas SenseiDE has a backup for.
pub fn restore_all(game: &GameInstall, journal: &mut Journal) -> Result<()> {
    prune_stale(game, journal)?;
    let names: Vec<String> = journal.active().iter().filter_map(|id| id.strip_prefix(TWEAK_PREFIX).map(str::to_string)).collect();
    restore(game, journal, &names)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, GameInstall, Journal) {
        let d = tempfile::tempdir().unwrap();
        let g = GameInstall { dir: d.path().join("game"), profile_dir: None, steam_id: None, build: "101.103.1.0".into(), steam_dir: None, source: crate::game::Source::Manual };
        let a = atlas_dir(&g);
        std::fs::create_dir_all(&a).unwrap();
        std::fs::write(a.join("impact_dust.json"), b"{\"dust\":1}").unwrap();
        std::fs::write(a.join("blood.json"), b"{\"blood\":1}").unwrap();
        std::fs::write(a.join("readme.txt"), b"x").unwrap();
        let j = Journal::open(Some(d.path().join("app"))).unwrap();
        (d, g, j)
    }

    #[test]
    fn names() {
        assert_eq!(nice_name("impact_trebuchet_fire_atlas.json"), "Impact trebuchet fire");
        assert_eq!(nice_name("water_splashes2x2.json"), "Water splashes2x2");
    }

    #[test]
    fn disable_restore_same_build() {
        let (_d, g, mut j) = setup();
        let l = list(&g, &mut j).unwrap();
        assert_eq!(l.iter().map(|e| e.file.as_str()).collect::<Vec<_>>(), vec!["blood.json", "impact_dust.json"]);
        disable(&g, &mut j, &["impact_dust.json".into()]).unwrap();
        disable(&g, &mut j, &["impact_dust.json".into()]).unwrap(); // idempotent, keeps original backup
        let l = list(&g, &mut j).unwrap();
        assert!(l[1].disabled && l[1].has_backup && !l[0].disabled);
        restore(&g, &mut j, &["impact_dust.json".into()]).unwrap();
        assert_eq!(std::fs::read(atlas_dir(&g).join("impact_dust.json")).unwrap(), b"{\"dust\":1}");
        assert!(j.active().is_empty());
        assert!(disable(&g, &mut j, &["..\\evil.json".into()]).is_err());
    }

    #[test]
    fn backup_keyed_by_build() {
        let (_d, mut g, mut j) = setup();
        disable(&g, &mut j, &["impact_dust.json".into(), "blood.json".into()]).unwrap();
        let dir = j.backup_dir(&tweak_id("blood.json")).join("101.103.1.0");
        assert!(dir.is_dir());

        // Game update: Steam restored blood.json (new content), impact_dust.json stayed empty.
        g.build = "101.103.2.0".into();
        std::fs::write(atlas_dir(&g).join("blood.json"), b"{\"blood\":2}").unwrap();
        let l = list(&g, &mut j).unwrap();
        let blood = l.iter().find(|e| e.file == "blood.json").unwrap();
        let dust = l.iter().find(|e| e.file == "impact_dust.json").unwrap();
        assert!(!blood.disabled && !blood.has_backup);
        assert!(dust.disabled && !dust.has_backup);
        assert!(j.active().is_empty(), "stale backups discarded");
        assert!(!dir.exists());

        // The old-build backup is never restored over the new build.
        let err = restore(&g, &mut j, &["impact_dust.json".into()]).unwrap_err();
        assert!(format!("{err}").contains("Verify integrity"));
        assert_eq!(std::fs::read(atlas_dir(&g).join("impact_dust.json")).unwrap(), b"");
        assert_eq!(std::fs::read(atlas_dir(&g).join("blood.json")).unwrap(), b"{\"blood\":2}");

        // Disabling on the new build backs up the new file.
        disable(&g, &mut j, &["blood.json".into()]).unwrap();
        assert!(j.backup_dir(&tweak_id("blood.json")).join("101.103.2.0").is_dir());
        restore_all(&g, &mut j).unwrap();
        assert_eq!(std::fs::read(atlas_dir(&g).join("blood.json")).unwrap(), b"{\"blood\":2}");
    }
}
