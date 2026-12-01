//! Undo log. Lives in %APPDATA%\SenseiDE\journal.json, file backups in
//! %APPDATA%\SenseiDE\backup\<tweak id>\<game build>\...
//! A tweak records the original only the first time (re-applying must not overwrite the
//! original backup with an already-tweaked value).
//!
//! Every `remember_*` call saves the journal to disk (atomically) before it returns, so the
//! original is safe before the caller changes anything.

use crate::reg::{self, Hive};
use crate::util;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Saved {
    /// Registry value: hive ("HKCU"/"HKLM"), key, name, original (None = did not exist).
    Reg { hive: String, key: String, name: String, original: Option<RegData> },
    /// File: original path, backup path (None = file did not exist before), sha256 of the original.
    File { path: PathBuf, backup: Option<PathBuf>, sha256: Option<String> },
    /// Free-form for things like the active power scheme GUID.
    /// Some keys are undone on restore (see [`crate::tweaks::restore_note`]); others are just data.
    Note { key: String, value: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum RegData {
    Dword(u32),
    Qword(u64),
    Sz(String),
    Binary(Vec<u8>),
    /// REG_EXPAND_SZ (kept apart from Sz so a restore writes the same type back).
    ExpandSz(String),
    /// Any other value type, byte for byte.
    Other { kind: u32, data: Vec<u8> },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub tweak: String,
    pub when: String,
    pub build: String,
    pub saved: Vec<Saved>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Journal {
    pub entries: Vec<Entry>,
    #[serde(skip)]
    pub root: PathBuf,
    /// Refuse to restore files while AoE2DE_s.exe has them in use (see
    /// [`crate::game::check_writable`]). `open` turns it on.
    #[serde(skip)]
    pub guard_running: bool,
}

impl Journal {
    /// Load from %APPDATA%\SenseiDE (or `root` in tests).
    pub fn open(root: Option<PathBuf>) -> anyhow::Result<Journal> {
        let root = match root {
            Some(r) => r,
            None => util::app_dir()?,
        };
        std::fs::create_dir_all(&root).with_context(|| format!("creating {}", root.display()))?;
        let path = root.join("journal.json");
        let mut j: Journal = if path.exists() {
            let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
            serde_json::from_slice(&bytes).with_context(|| format!("{} is damaged", path.display()))?
        } else {
            Journal::default()
        };
        j.root = root;
        j.guard_running = true;
        Ok(j)
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let bytes = serde_json::to_vec_pretty(self)?;
        util::write_atomic(&self.root.join("journal.json"), &bytes)
    }

    fn entry_mut(&mut self, tweak: &str, build: &str) -> &mut Entry {
        let i = match self.entries.iter().position(|e| e.tweak == tweak) {
            Some(i) => i,
            None => {
                self.entries.push(Entry { tweak: tweak.into(), when: util::now_string(), build: build.into(), saved: Vec::new() });
                self.entries.len() - 1
            }
        };
        &mut self.entries[i]
    }

    pub fn entry(&self, tweak: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.tweak == tweak)
    }

    pub fn has(&self, tweak: &str) -> bool {
        self.entry(tweak).is_some()
    }

    /// Record an original registry value, once per (tweak, key, name).
    pub fn remember_reg(&mut self, tweak: &str, build: &str, hive: &str, key: &str, name: &str) -> anyhow::Result<()> {
        let h = Hive::parse(hive)?;
        let already = self.entry(tweak).is_some_and(|e| {
            e.saved.iter().any(|s| matches!(s, Saved::Reg { hive: sh, key: sk, name: sn, .. }
                if sh.eq_ignore_ascii_case(h.as_str()) && sk.eq_ignore_ascii_case(key) && sn.eq_ignore_ascii_case(name)))
        });
        if already {
            return Ok(());
        }
        let original = reg::read(h, key, name)?;
        self.entry_mut(tweak, build).saved.push(Saved::Reg { hive: h.as_str().into(), key: key.into(), name: name.into(), original });
        self.save()
    }

    /// Back up a file, once per (tweak, path).
    pub fn remember_file(&mut self, tweak: &str, build: &str, path: &std::path::Path) -> anyhow::Result<()> {
        let np = util::norm_path(path);
        let already = self
            .entry(tweak)
            .is_some_and(|e| e.saved.iter().any(|s| matches!(s, Saved::File { path: p, .. } if util::norm_path(p) == np)));
        if already {
            return Ok(());
        }
        let entry_build = self.entry(tweak).map(|e| e.build.clone()).unwrap_or_else(|| build.to_string());
        let saved = if path.is_file() {
            let dir = self.backup_dir(tweak).join(util::safe_component(&entry_build));
            std::fs::create_dir_all(&dir)?;
            let tag = &util::sha256_bytes(np.as_bytes())[..12];
            let fname = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
            let backup = dir.join(format!("{tag}_{}", util::safe_component(&fname)));
            let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
            util::write_atomic(&backup, &bytes)?;
            let sha = util::sha256_bytes(&bytes);
            if util::sha256_file(&backup)? != sha {
                bail!("backup of {} did not verify", path.display());
            }
            Saved::File { path: path.to_path_buf(), backup: Some(backup), sha256: Some(sha) }
        } else if path.exists() {
            bail!("{} is not a file", path.display());
        } else {
            Saved::File { path: path.to_path_buf(), backup: None, sha256: None }
        };
        self.entry_mut(tweak, build).saved.push(saved);
        self.save()
    }

    pub fn remember_note(&mut self, tweak: &str, build: &str, key: &str, value: &str) -> anyhow::Result<()> {
        if self.note(tweak, key).is_some() {
            return Ok(());
        }
        self.entry_mut(tweak, build).saved.push(Saved::Note { key: key.into(), value: value.into() });
        self.save()
    }

    /// Put everything recorded for `tweak` back and drop its entry.
    /// Restoring is idempotent: on error the entry stays so it can be retried.
    pub fn restore(&mut self, tweak: &str) -> anyhow::Result<()> {
        let Some(entry) = self.entry(tweak).cloned() else { return Ok(()) };
        if self.guard_running {
            for s in &entry.saved {
                if let Saved::File { path, .. } = s {
                    crate::game::check_writable(path)?;
                }
            }
        }
        let mut errors = Vec::new();
        for s in entry.saved.iter().rev() {
            if let Err(e) = self.restore_one(tweak, s) {
                errors.push(format!("{e:#}"));
            }
        }
        if !errors.is_empty() {
            bail!("could not fully undo {tweak}: {}", errors.join("; "));
        }
        self.forget(tweak)
    }

    fn restore_one(&self, tweak: &str, s: &Saved) -> Result<()> {
        match s {
            Saved::Reg { hive, key, name, original } => reg::restore(Hive::parse(hive)?, key, name, original.as_ref()),
            Saved::File { path, backup: Some(b), sha256 } => {
                let bytes = std::fs::read(b).with_context(|| format!("backup {} is missing", b.display()))?;
                if let Some(sha) = sha256 {
                    if &util::sha256_bytes(&bytes) != sha {
                        bail!("backup {} is damaged", b.display());
                    }
                }
                util::write_atomic(path, &bytes)
            }
            Saved::File { path, backup: None, .. } => {
                if path.is_file() {
                    std::fs::remove_file(path).with_context(|| format!("removing {}", path.display()))?;
                }
                Ok(())
            }
            Saved::Note { key, value } => crate::tweaks::restore_note(&self.root, self.guard_running, tweak, key, value),
        }
    }

    /// Undo every tweak, newest first. Keeps going past failures and reports them all.
    pub fn restore_all(&mut self) -> anyhow::Result<()> {
        let ids: Vec<String> = self.entries.iter().rev().map(|e| e.tweak.clone()).collect();
        let mut errors = Vec::new();
        for id in ids {
            if let Err(e) = self.restore(&id) {
                errors.push(format!("{e:#}"));
            }
        }
        if errors.is_empty() { Ok(()) } else { Err(anyhow!(errors.join("\n"))) }
    }

    /// Drop the entry for `tweak` and its backups without restoring anything
    /// (used when a backup is stale, e.g. Steam already put the file back).
    pub fn forget(&mut self, tweak: &str) -> anyhow::Result<()> {
        let before = self.entries.len();
        self.entries.retain(|e| e.tweak != tweak);
        let dir = self.backup_dir(tweak);
        if dir.exists() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        if self.entries.len() != before { self.save() } else { Ok(()) }
    }

    /// Tweaks that currently have something recorded.
    pub fn active(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.tweak.clone()).collect()
    }

    pub fn note(&self, tweak: &str, key: &str) -> Option<String> {
        self.entry(tweak)?.saved.iter().find_map(|s| match s {
            Saved::Note { key: k, value } if k == key => Some(value.clone()),
            _ => None,
        })
    }

    /// Where backups for one tweak live.
    pub fn backup_dir(&self, tweak: &str) -> PathBuf {
        self.root.join("backup").join(util::safe_component(tweak))
    }

    /// The saved original of one file, if this tweak backed it up.
    pub fn saved_file(&self, tweak: &str, path: &Path) -> Option<&Saved> {
        let np = util::norm_path(path);
        self.entry(tweak)?.saved.iter().find(|s| matches!(s, Saved::File { path: p, .. } if util::norm_path(p) == np))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reg::tests::TestKey;

    #[test]
    fn reg_remember_restore_idempotent() {
        let d = tempfile::tempdir().unwrap();
        let k = TestKey::new("journal");
        let h = Hive::CurrentUser;
        reg::write(h, &k.0, "a", &RegData::Dword(7)).unwrap();
        let mut j = Journal::open(Some(d.path().to_path_buf())).unwrap();

        j.remember_reg("t", "1.0", "HKCU", &k.0, "a").unwrap();
        j.remember_reg("t", "1.0", "HKCU", &k.0, "b").unwrap();
        reg::write(h, &k.0, "a", &RegData::Dword(0)).unwrap();
        reg::write(h, &k.0, "b", &RegData::Sz("new".into())).unwrap();
        // Re-apply: must not overwrite the stored originals with tweaked values.
        j.remember_reg("t", "1.0", "HKCU", &k.0, "a").unwrap();
        j.remember_reg("t", "1.0", "HKCU", &k.0, "b").unwrap();
        assert_eq!(j.entry("t").unwrap().saved.len(), 2);

        // Survives a reload.
        let mut j = Journal::open(Some(d.path().to_path_buf())).unwrap();
        assert_eq!(j.active(), vec!["t".to_string()]);
        j.restore("t").unwrap();
        assert_eq!(reg::read(h, &k.0, "a").unwrap(), Some(RegData::Dword(7)));
        assert_eq!(reg::read(h, &k.0, "b").unwrap(), None);
        assert!(j.active().is_empty());
        j.restore("t").unwrap(); // nothing left: no-op
        assert_eq!(reg::read(h, &k.0, "a").unwrap(), Some(RegData::Dword(7)));
    }

    #[test]
    fn file_remember_restore_idempotent() {
        let d = tempfile::tempdir().unwrap();
        let game = tempfile::tempdir().unwrap();
        let f = game.path().join("x.json");
        let g = game.path().join("new.bin");
        std::fs::write(&f, b"original").unwrap();
        let mut j = Journal::open(Some(d.path().join("app"))).unwrap();

        j.remember_file("t", "b1", &f).unwrap();
        j.remember_file("t", "b1", &g).unwrap();
        std::fs::write(&f, b"").unwrap();
        std::fs::write(&g, b"created").unwrap();
        j.remember_file("t", "b1", &f).unwrap(); // second apply: keeps the first backup
        match j.saved_file("t", &f).unwrap() {
            Saved::File { backup: Some(b), sha256: Some(s), .. } => {
                assert!(b.starts_with(d.path().join("app").join("backup").join("t").join("b1")));
                assert_eq!(std::fs::read(b).unwrap(), b"original");
                assert_eq!(s, &util::sha256_bytes(b"original"));
            }
            other => panic!("{other:?}"),
        }
        j.restore("t").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"original");
        assert!(!g.exists());
        assert!(!j.backup_dir("t").exists());
        j.restore("t").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"original");
    }

    #[test]
    fn damaged_backup_is_refused_and_kept() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("x.bin");
        std::fs::write(&f, b"original").unwrap();
        let mut j = Journal::open(Some(d.path().join("app"))).unwrap();
        j.remember_file("t", "b1", &f).unwrap();
        let Some(Saved::File { backup: Some(b), .. }) = j.saved_file("t", &f).cloned() else { panic!() };
        std::fs::write(&b, b"damaged!").unwrap();
        std::fs::write(&f, b"changed").unwrap();
        assert!(j.restore("t").is_err());
        assert!(j.has("t"));
        assert_eq!(std::fs::read(&f).unwrap(), b"changed");
    }

    #[test]
    fn notes_once_and_restore_all() {
        let d = tempfile::tempdir().unwrap();
        let mut j = Journal::open(Some(d.path().to_path_buf())).unwrap();
        j.remember_note("a", "1", "k", "first").unwrap();
        j.remember_note("a", "1", "k", "second").unwrap();
        j.remember_note("b", "1", "plain", "x").unwrap();
        assert_eq!(j.note("a", "k").as_deref(), Some("first"));
        j.restore_all().unwrap();
        assert!(j.entries.is_empty());
        assert!(Journal::open(Some(d.path().to_path_buf())).unwrap().entries.is_empty());
    }
}
