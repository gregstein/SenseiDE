//! The separate, undoable Patches section. Each patch is a manifest of whole-file replacements
//! in the install (render/asset side only, never the exe or `.dat`), pinned to one game build
//! and to the SHA-256 of every file before and after.
//!
//! * apply: refuses on another build, verifies every `sha256_before` first (all-or-nothing),
//!   journals a backup of each file, then writes; a failed write rolls back what was written.
//! * revert / auto-revert: a file is restored only while it still has our `sha256_after`;
//!   if a game update already replaced it, the old backup is dropped, never restored.

use crate::journal::Saved;
use crate::{util, GameInstall, Journal};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

pub const TWEAK_PREFIX: &str = "patch/";
const AFTER_NOTE: &str = "after:";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum PatchSource {
    /// Bytes compiled into SenseiDE (`Cow::Borrowed(include_bytes!(..))`).
    #[serde(skip)]
    Embedded(std::borrow::Cow<'static, [u8]>),
    /// Bytes carried in the manifest itself.
    Bytes(Vec<u8>),
    /// A file next to the manifest (or absolute).
    File(PathBuf),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PatchFile {
    /// Relative to the game folder, e.g. `resources\_common\...`.
    pub rel_path: String,
    /// Lowercase hex. Empty = the file must not exist yet (the patch adds it).
    pub sha256_before: String,
    pub sha256_after: String,
    pub source: PatchSource,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Patch {
    pub id: String,
    pub title: String,
    pub summary: String,
    /// Exact AoE2DE_s.exe file version this patch was made for.
    pub game_build: String,
    pub files: Vec<PatchFile>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PatchStatus {
    NotApplied,
    Applied,
    /// Applied earlier, but the game was updated / the files changed since.
    Stale,
    /// Wrong build or unexpected files; the reason is for the UI.
    Unsupported(String),
}

/// Built-in patches (none for current builds).
pub fn builtin() -> Vec<Patch> {
    Vec::new()
}

pub fn tweak_id(patch_id: &str) -> String {
    format!("{TWEAK_PREFIX}{patch_id}")
}

fn target(game: &GameInstall, rel: &str) -> Result<PathBuf> {
    let p = Path::new(rel);
    if rel.is_empty() || p.is_absolute() || p.components().any(|c| !matches!(c, Component::Normal(_))) {
        bail!("bad patch path {rel}");
    }
    Ok(game.dir.join(p))
}

fn hash_of(path: &Path) -> Option<String> {
    path.is_file().then(|| util::sha256_file(path).ok()).flatten()
}

fn matches(hash: &Option<String>, want: &str) -> bool {
    if want.is_empty() { hash.is_none() } else { hash.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(want)) }
}

fn source_bytes(src: &PatchSource) -> Result<Vec<u8>> {
    Ok(match src {
        PatchSource::Embedded(b) => b.to_vec(),
        PatchSource::Bytes(b) => b.clone(),
        PatchSource::File(p) => std::fs::read(p).with_context(|| format!("reading {}", p.display()))?,
    })
}

pub fn status(game: &GameInstall, journal: &Journal, patch: &Patch) -> PatchStatus {
    let hashes: Vec<Option<String>> = match patch.files.iter().map(|f| target(game, &f.rel_path).map(|p| hash_of(&p))).collect() {
        Ok(h) => h,
        Err(e) => return PatchStatus::Unsupported(format!("{e:#}")),
    };
    let all_after = patch.files.iter().zip(&hashes).all(|(f, h)| matches(h, &f.sha256_after));
    let all_before = patch.files.iter().zip(&hashes).all(|(f, h)| matches(h, &f.sha256_before));
    if let Some(e) = journal.entry(&tweak_id(&patch.id)) {
        return if e.build == game.build && all_after { PatchStatus::Applied } else { PatchStatus::Stale };
    }
    if game.build != patch.game_build {
        return PatchStatus::Unsupported(format!("Made for game version {}; you have {}.", patch.game_build, game.build));
    }
    if all_before {
        PatchStatus::NotApplied
    } else if all_after {
        PatchStatus::Applied
    } else {
        PatchStatus::Unsupported("Your game files differ from what this patch expects. Verify the game files in Steam first.".into())
    }
}

pub fn apply(game: &GameInstall, journal: &mut Journal, patch: &Patch) -> Result<()> {
    game.ensure_closed()?;
    match status(game, journal, patch) {
        PatchStatus::NotApplied => {}
        PatchStatus::Applied => return Ok(()),
        PatchStatus::Stale => bail!("This patch is out of date; undo it first."),
        PatchStatus::Unsupported(why) => bail!(why),
    }
    // Verify everything before touching anything.
    let mut plan = Vec::new();
    for f in &patch.files {
        let path = target(game, &f.rel_path)?;
        if !matches(&hash_of(&path), &f.sha256_before) {
            bail!("{} does not match the expected original", f.rel_path);
        }
        let bytes = source_bytes(&f.source)?;
        if !util::sha256_bytes(&bytes).eq_ignore_ascii_case(&f.sha256_after) {
            bail!("patch content for {} is damaged", f.rel_path);
        }
        plan.push((path, bytes, f));
    }
    let id = tweak_id(&patch.id);
    for (path, _, f) in &plan {
        journal.remember_note(&id, &game.build, &format!("{AFTER_NOTE}{}", util::norm_path(path)), &f.sha256_after.to_lowercase())?;
        journal.remember_file(&id, &game.build, path)?;
    }
    for (path, bytes, _) in &plan {
        if let Err(e) = util::write_atomic(path, bytes) {
            let rb = revert_entry(game, journal, &id);
            return Err(e.context(match rb {
                Ok(()) => "patch failed and was rolled back".to_string(),
                Err(r) => format!("patch failed and rollback failed too: {r:#}"),
            }));
        }
    }
    Ok(())
}

pub fn revert(game: &GameInstall, journal: &mut Journal, patch: &Patch) -> Result<()> {
    revert_entry(game, journal, &tweak_id(&patch.id))
}

/// Undo a patch from its journal entry alone (works without the manifest).
/// Files still carrying the patch are restored; files a game update replaced are left alone.
pub fn revert_entry(game: &GameInstall, journal: &mut Journal, id: &str) -> Result<()> {
    let Some(entry) = journal.entry(id).cloned() else { return Ok(()) };
    game.ensure_closed()?;
    let after_of = |p: &Path| journal.note(id, &format!("{AFTER_NOTE}{}", util::norm_path(p)));
    for s in &entry.saved {
        let Saved::File { path, backup, sha256 } = s else { continue };
        let Some(after) = after_of(path) else { continue };
        if !matches(&hash_of(path), &after) {
            continue; // replaced since (game update / verify): never put an old file back
        }
        match backup {
            Some(b) => {
                let bytes = std::fs::read(b).with_context(|| format!("backup {} is missing", b.display()))?;
                if sha256.as_deref().is_some_and(|h| h != util::sha256_bytes(&bytes)) {
                    bail!("backup {} is damaged", b.display());
                }
                util::write_atomic(path, &bytes)?;
            }
            None => std::fs::remove_file(path).with_context(|| format!("removing {}", path.display()))?,
        }
    }
    journal.forget(id)
}

/// On startup: undo patches that went stale (game updated, or files changed).
/// Returns the patch ids that were cleaned up.
pub fn auto_revert_stale(game: &GameInstall, journal: &mut Journal) -> Result<Vec<String>> {
    let mut stale = Vec::new();
    for e in journal.entries.iter().filter(|e| e.tweak.starts_with(TWEAK_PREFIX)) {
        let changed = e.saved.iter().any(|s| match s {
            Saved::File { path, .. } => journal
                .note(&e.tweak, &format!("{AFTER_NOTE}{}", util::norm_path(path)))
                .is_none_or(|after| !matches(&hash_of(path), &after)),
            _ => false,
        });
        if e.build != game.build || changed {
            stale.push(e.tweak.clone());
        }
    }
    if stale.is_empty() {
        return Ok(stale);
    }
    game.ensure_closed()?;
    for id in &stale {
        revert_entry(game, journal, id)?;
    }
    Ok(stale.into_iter().map(|id| id[TWEAK_PREFIX.len()..].to_string()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, GameInstall, Journal, Patch) {
        let d = tempfile::tempdir().unwrap();
        let g = GameInstall { dir: d.path().join("game"), profile_dir: None, steam_id: None, build: "101.1".into(), steam_dir: None, source: crate::game::Source::Manual };
        std::fs::create_dir_all(g.dir.join("res")).unwrap();
        std::fs::write(g.dir.join("res").join("a.json"), b"A original").unwrap();
        std::fs::write(g.dir.join("res").join("b.json"), b"B original").unwrap();
        let j = Journal::open(Some(d.path().join("app"))).unwrap();
        let f = |rel: &str, before: &[u8], after: &'static [u8]| PatchFile {
            rel_path: rel.into(),
            sha256_before: if before.is_empty() { String::new() } else { util::sha256_bytes(before) },
            sha256_after: util::sha256_bytes(after),
            source: PatchSource::Embedded(std::borrow::Cow::Borrowed(after)),
        };
        let p = Patch {
            id: "light".into(),
            title: "Light".into(),
            summary: "".into(),
            game_build: "101.1".into(),
            files: vec![f(r"res\a.json", b"A original", b"A patched"), f(r"res\b.json", b"B original", b"B patched"), f(r"res\new.json", b"", b"N")],
        };
        (d, g, j, p)
    }

    #[test]
    fn status_transitions() {
        let (_d, mut g, mut j, p) = setup();
        assert_eq!(status(&g, &j, &p), PatchStatus::NotApplied);
        apply(&g, &mut j, &p).unwrap();
        apply(&g, &mut j, &p).unwrap();
        assert_eq!(status(&g, &j, &p), PatchStatus::Applied);
        assert_eq!(std::fs::read(g.dir.join(r"res\new.json")).unwrap(), b"N");
        revert(&g, &mut j, &p).unwrap();
        assert_eq!(status(&g, &j, &p), PatchStatus::NotApplied);
        assert_eq!(std::fs::read(g.dir.join(r"res\a.json")).unwrap(), b"A original");
        assert!(!g.dir.join(r"res\new.json").exists());

        // Game update: Steam replaces a.json, b.json keeps our content.
        apply(&g, &mut j, &p).unwrap();
        g.build = "101.2".into();
        std::fs::write(g.dir.join(r"res\a.json"), b"A from update").unwrap();
        assert_eq!(status(&g, &j, &p), PatchStatus::Stale);
        assert_eq!(auto_revert_stale(&g, &mut j).unwrap(), vec!["light".to_string()]);
        assert_eq!(std::fs::read(g.dir.join(r"res\a.json")).unwrap(), b"A from update");
        assert_eq!(std::fs::read(g.dir.join(r"res\b.json")).unwrap(), b"B original");
        assert!(matches!(status(&g, &j, &p), PatchStatus::Unsupported(_)));
        assert!(apply(&g, &mut j, &p).is_err());
        assert!(auto_revert_stale(&g, &mut j).unwrap().is_empty());
    }

    #[test]
    fn all_or_nothing() {
        let (_d, g, mut j, mut p) = setup();
        std::fs::write(g.dir.join(r"res\b.json"), b"B modded").unwrap();
        assert!(matches!(status(&g, &j, &p), PatchStatus::Unsupported(_)));
        assert!(apply(&g, &mut j, &p).is_err());
        assert_eq!(std::fs::read(g.dir.join(r"res\a.json")).unwrap(), b"A original");
        assert!(j.active().is_empty());

        std::fs::write(g.dir.join(r"res\b.json"), b"B original").unwrap();
        p.files[1].source = PatchSource::Bytes(b"wrong".to_vec());
        assert!(apply(&g, &mut j, &p).is_err());
        assert_eq!(std::fs::read(g.dir.join(r"res\a.json")).unwrap(), b"A original");

        p.files[1].rel_path = r"..\evil.json".into();
        assert!(apply(&g, &mut j, &p).is_err());
        assert!(builtin().is_empty());
    }
}
