//! Mods in `<profile>\mods\subscribed` (Steam/ageofempires.com subscriptions, folders named
//! `<id>_<name>`) and `<profile>\mods\local`. List, export to zip, delete to the Recycle Bin,
//! and make an offline copy of a subscribed mod in `mods\local` (never into the install).
//!
//! Enabled state comes from `<profile>\mods\mod-status.json`:
//! `{"Mods":[{"Enabled":true,"Path":"subscribed//2589_Advanced Idle Pointer","Priority":1,
//! "Title":"...","WorkshopID":2589,...}]}`.

use crate::game::check_writable;
use crate::{util, GameInstall};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModKind {
    Subscribed,
    Local,
}

impl ModKind {
    pub fn folder(self) -> &'static str {
        match self { ModKind::Subscribed => "subscribed", ModKind::Local => "local" }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mod {
    pub kind: ModKind,
    /// Folder name, e.g. "2589_Advanced Idle Pointer".
    pub dir_name: String,
    /// Name without the numeric id prefix.
    pub name: String,
    /// Mod id from the folder prefix (subscribed mods).
    pub id: Option<u64>,
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// From info.json, if present.
    pub title: Option<String>,
    pub author: Option<String>,
    /// From mod-status.json; `None` if the game has no entry for it.
    pub enabled: Option<bool>,
    /// Load priority from mod-status.json.
    pub priority: Option<i64>,
}

impl Mod {
    /// What the UI should show as the name.
    pub fn display_name(&self) -> &str {
        self.title.as_deref().filter(|t| !t.trim().is_empty()).unwrap_or(&self.name)
    }
}

/// "2589_Advanced Idle Pointer" -> (Some(2589), "Advanced Idle Pointer")
pub fn split_id(dir_name: &str) -> (Option<u64>, String) {
    if let Some((id, rest)) = dir_name.split_once('_') {
        if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) && !rest.is_empty() {
            return (id.parse().ok(), rest.to_string());
        }
    }
    (None, dir_name.to_string())
}

/// The game writes info.json with raw newlines inside strings; replace control characters
/// before parsing.
pub(crate) fn lenient_json(bytes: &[u8]) -> Option<serde_json::Value> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let cleaned: Vec<u8> = bytes.iter().map(|&b| if b < 0x20 { b' ' } else { b }).collect();
    serde_json::from_slice(&cleaned).ok()
}

fn status_key(path: &str) -> String {
    let mut s = path.replace('\\', "/").to_lowercase();
    while s.contains("//") {
        s = s.replace("//", "/");
    }
    s.trim_matches('/').to_string()
}

/// mod-status.json as (normalized "kind/dir" path -> (enabled, priority)).
fn read_status(mods_dir: &Path) -> std::collections::HashMap<String, (bool, Option<i64>)> {
    let mut out = std::collections::HashMap::new();
    let Ok(bytes) = std::fs::read(mods_dir.join("mod-status.json")) else { return out };
    let Some(v) = lenient_json(&bytes) else { return out };
    for m in v.get("Mods").and_then(|m| m.as_array()).into_iter().flatten() {
        if let Some(p) = m.get("Path").and_then(|p| p.as_str()) {
            let enabled = m.get("Enabled").and_then(|e| e.as_bool()).unwrap_or(false);
            out.insert(status_key(p), (enabled, m.get("Priority").and_then(|p| p.as_i64())));
        }
    }
    out
}

pub fn mods_dir(game: &GameInstall) -> Result<PathBuf> {
    game.mods_dir().context("No AoE2 profile folder found. Start the game once.")
}

/// Subscribed then local mods, each newest first.
pub fn list(game: &GameInstall) -> Result<Vec<Mod>> {
    list_in(&mods_dir(game)?)
}

pub fn list_in(mods: &Path) -> Result<Vec<Mod>> {
    let status = read_status(mods);
    let mut out = Vec::new();
    for kind in [ModKind::Subscribed, ModKind::Local] {
        let dir = mods.join(kind.folder());
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut group = Vec::new();
        for e in rd.filter_map(|e| e.ok()) {
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let dir_name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            let (id, name) = match kind {
                ModKind::Subscribed => split_id(&dir_name),
                ModKind::Local => (None, dir_name.clone()),
            };
            let info = std::fs::read(path.join("info.json")).ok().and_then(|b| lenient_json(&b));
            let field = |k: &str| info.as_ref().and_then(|v| v.get(k)).and_then(|v| v.as_str()).map(|s| s.trim().to_string());
            let st = status.get(&status_key(&format!("{}/{}", kind.folder(), dir_name)));
            group.push(Mod {
                kind,
                id,
                name,
                size: util::tree_size(&path),
                modified: e.metadata().ok().and_then(|m| m.modified().ok()),
                title: field("Title"),
                author: field("Author"),
                enabled: st.map(|s| s.0),
                priority: st.and_then(|s| s.1),
                dir_name,
                path,
            });
        }
        group.sort_by(|a, b| b.modified.cmp(&a.modified));
        out.extend(group);
    }
    Ok(out)
}

/// Zip the selected mods (as `subscribed/<folder>/...` and `local/<folder>/...`).
pub fn export(mods: &[Mod], zip_path: &Path) -> Result<()> {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    if mods.is_empty() {
        bail!("no mods selected");
    }
    let tmp = zip_path.with_extension("zip.sensei-tmp");
    let result = (|| -> Result<()> {
        let f = std::fs::File::create(&tmp).with_context(|| format!("creating {}", tmp.display()))?;
        let mut z = zip::ZipWriter::new(std::io::BufWriter::new(f));
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for m in mods {
            let base = format!("{}/{}", m.kind.folder(), m.dir_name);
            for e in walkdir::WalkDir::new(&m.path).sort_by_file_name() {
                let e = e?;
                let rel = e.path().strip_prefix(&m.path)?;
                let rel = rel.to_string_lossy().replace('\\', "/");
                let name = if rel.is_empty() { base.clone() } else { format!("{base}/{rel}") };
                if e.file_type().is_dir() {
                    z.add_directory(format!("{name}/"), opts)?;
                } else if e.file_type().is_file() {
                    z.start_file(name, opts)?;
                    let bytes = std::fs::read(e.path()).with_context(|| format!("reading {}", e.path().display()))?;
                    z.write_all(&bytes)?;
                }
            }
        }
        z.finish()?.flush()?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, zip_path).with_context(|| format!("writing {}", zip_path.display()))?;
    Ok(())
}

fn ensure_mod_path(game: &GameInstall, m: &Mod) -> Result<()> {
    let root = mods_dir(game)?;
    let parent = root.join(m.kind.folder());
    if m.path.parent().map(util::norm_path) != Some(util::norm_path(&parent)) || !m.path.is_dir() {
        bail!("{} is not a mod folder", m.path.display());
    }
    Ok(())
}

/// Move the selected mod folders to the Recycle Bin (undoable from Explorer).
pub fn delete(game: &GameInstall, mods: &[Mod]) -> Result<()> {
    for m in mods {
        ensure_mod_path(game, m)?;
        check_writable(&m.path)?;
    }
    recycle(&mods.iter().map(|m| m.path.clone()).collect::<Vec<_>>())
}

/// Send files/folders to the Recycle Bin with SHFileOperationW(FOF_ALLOWUNDO).
pub fn recycle(paths: &[PathBuf]) -> Result<()> {
    use windows_sys::Win32::UI::Shell::*;
    if paths.is_empty() {
        return Ok(());
    }
    let mut from: Vec<u16> = Vec::new();
    for p in paths {
        if !p.is_absolute() {
            bail!("refusing a relative path: {}", p.display());
        }
        from.extend(util::wide_path(p)); // each NUL-terminated
    }
    from.push(0); // list ends with a double NUL
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16;
    let rc = unsafe { SHFileOperationW(&mut op) };
    if rc != 0 {
        bail!("could not move to the Recycle Bin (error {rc:#x})");
    }
    if op.fAnyOperationsAborted != 0 {
        bail!("moving to the Recycle Bin was cancelled");
    }
    Ok(())
}

fn safe_folder_name(s: &str) -> String {
    let out: String = s.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    let out = out.trim().trim_end_matches('.').to_string();
    if out.is_empty() { "Mod".into() } else { out }
}

/// Copy a subscribed mod into `mods\local\<name>` so it keeps working offline / after
/// unsubscribing. Never overwrites an existing local mod. Returns the new folder.
pub fn make_offline_copy(game: &GameInstall, m: &Mod) -> Result<PathBuf> {
    if m.kind != ModKind::Subscribed {
        bail!("{} is already a local mod", m.name);
    }
    ensure_mod_path(game, m)?;
    let local = mods_dir(game)?.join("local");
    let dst = local.join(safe_folder_name(&m.name));
    if dst.exists() {
        bail!("a local mod named \"{}\" already exists", m.name);
    }
    check_writable(&dst)?;
    std::fs::create_dir_all(&local)?;
    let tmp = local.join(format!(".{}.sensei-tmp", safe_folder_name(&m.name)));
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    if let Err(e) = util::copy_tree(&m.path, &tmp) {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, &dst).with_context(|| format!("creating {}", dst.display()))?;
    Ok(dst)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, GameInstall) {
        let d = tempfile::tempdir().unwrap();
        let prof = d.path().join("76561198000000001");
        let sub = prof.join("mods").join("subscribed").join("2589_Advanced Idle Pointer");
        std::fs::create_dir_all(sub.join("resources").join("_common")).unwrap();
        std::fs::write(sub.join("info.json"), b"{\"Author\":\"Someone\",\"Description\":\"line one\nline two\",\"Title\":\"Advanced Idle Pointer\"}").unwrap();
        std::fs::write(sub.join("resources").join("_common").join("a.bin"), vec![7u8; 1000]).unwrap();
        let loc = prof.join("mods").join("local").join("My Mod");
        std::fs::create_dir_all(&loc).unwrap();
        std::fs::write(loc.join("x.txt"), b"hello").unwrap();
        std::fs::write(
            prof.join("mods").join("mod-status.json"),
            br#"{"Mods":[{"CheckSum":"1","Enabled":true,"Path":"subscribed//2589_Advanced Idle Pointer","Priority":1,"Title":"Advanced Idle Pointer","WorkshopID":2589},{"Enabled":false,"Path":"local//My Mod","Priority":2}]}"#,
        )
        .unwrap();
        let g = GameInstall { dir: d.path().join("game"), profile_dir: Some(prof), steam_id: None, build: "b".into(), steam_dir: None, source: crate::game::Source::Manual };
        (d, g)
    }

    #[test]
    fn lists_with_status_and_info() {
        let (_d, g) = setup();
        let l = list(&g).unwrap();
        assert_eq!(l.len(), 2);
        let s = &l[0];
        assert_eq!((s.kind, s.id, s.name.as_str()), (ModKind::Subscribed, Some(2589), "Advanced Idle Pointer"));
        assert_eq!((s.author.as_deref(), s.enabled, s.priority, s.size), (Some("Someone"), Some(true), Some(1), 1000 + s.path.join("info.json").metadata().unwrap().len()));
        assert_eq!((l[1].kind, l[1].enabled, l[1].id), (ModKind::Local, Some(false), None));
        assert_eq!(split_id("12_a_b"), (Some(12), "a_b".to_string()));
        assert_eq!(split_id("abc_x"), (None, "abc_x".to_string()));
    }

    #[test]
    fn export_and_offline_copy() {
        let (d, g) = setup();
        let l = list(&g).unwrap();
        let z = d.path().join("out.zip");
        export(&l, &z).unwrap();
        let mut a = zip::ZipArchive::new(std::fs::File::open(&z).unwrap()).unwrap();
        let names: Vec<String> = (0..a.len()).map(|i| a.by_index(i).unwrap().name().to_string()).collect();
        assert!(names.contains(&"subscribed/2589_Advanced Idle Pointer/resources/_common/a.bin".to_string()));
        assert!(names.contains(&"local/My Mod/x.txt".to_string()));

        let dst = make_offline_copy(&g, &l[0]).unwrap();
        assert_eq!(dst, g.mods_dir().unwrap().join("local").join("Advanced Idle Pointer"));
        assert_eq!(std::fs::read(dst.join("resources").join("_common").join("a.bin")).unwrap(), vec![7u8; 1000]);
        assert!(make_offline_copy(&g, &l[0]).is_err(), "never overwrites");
        assert!(make_offline_copy(&g, &l[1]).is_err(), "local mods are not copied");
        assert_eq!(list(&g).unwrap().len(), 3);
    }

    #[test]
    fn delete_rejects_foreign_paths() {
        let (d, g) = setup();
        let mut m = list(&g).unwrap().remove(0);
        m.path = d.path().to_path_buf();
        assert!(delete(&g, &[m]).is_err());
    }

    #[test]
    fn real_mods_read_only() {
        // Lists this PC's mods if present (read-only).
        let Ok(g) = GameInstall::detect(None) else { return };
        if g.mods_dir().is_some_and(|m| m.is_dir()) {
            let l = list(&g).unwrap();
            assert!(l.iter().all(|m| !m.name.is_empty()));
        }
    }
}
