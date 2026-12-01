//! Profile backups: hotkeys, game options, campaign progress (Player.nfp) and the mod list,
//! optionally with saved games / replays and local mods, in one zip. Restore after a
//! reinstall, or carry a setup to another PC. The game offers none of this.
//!
//! Zip layout: `manifest.json`, `profile/...`, `mods/mod-status.json`, `savegame/...`,
//! `mods/local/...`. Restoring writes those files back into the profile folder (files that
//! are not in the backup are left alone) and first saves the current state as a backup of
//! its own, so a restore can always be undone by restoring that one.

use crate::util::{self, tree_size};
use crate::GameInstall;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Include {
    /// Saved games and replays (`savegame`).
    pub saves: bool,
    /// Local mods (`mods\local`), which can be large.
    pub local_mods: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Manifest {
    pub label: String,
    pub created: String,
    pub build: String,
    pub account: String,
    pub include: Include,
    pub files: u64,
}

#[derive(Clone, Debug)]
pub struct BackupInfo {
    pub path: PathBuf,
    pub manifest: Manifest,
    pub bytes: u64,
}

/// `%APPDATA%\SenseiDE\backups`.
pub fn backups_dir() -> Result<PathBuf> {
    let d = util::app_dir()?.join("backups");
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

fn profile_root(game: &GameInstall) -> Result<PathBuf> {
    game.profile_dir.clone().context("the game's profile folder was not found (start the game once)")
}

/// (folder on disk, folder name in the zip) pairs to back up.
fn sources(root: &Path, inc: Include) -> Vec<(PathBuf, &'static str)> {
    let mut v = vec![(root.join("profile"), "profile")];
    if inc.saves {
        v.push((root.join("savegame"), "savegame"));
    }
    if inc.local_mods {
        v.push((root.join("mods").join("local"), "mods/local"));
    }
    v
}

/// Size the backup would have before compression.
pub fn estimate(game: &GameInstall, inc: Include) -> u64 {
    let Ok(root) = profile_root(game) else { return 0 };
    let status = std::fs::metadata(root.join("mods").join("mod-status.json")).map(|m| m.len()).unwrap_or(0);
    sources(&root, inc).iter().map(|(p, _)| tree_size(p)).sum::<u64>() + status
}

fn safe_name(s: &str) -> String {
    let out: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect();
    out.trim_matches('-').to_string()
}

/// Writes a backup of `root` (the profile folder: `...\<account id>`) to `zip_path`.
pub fn create_from(root: &Path, zip_path: &Path, manifest: &Manifest) -> Result<Manifest> {
    use zip::write::SimpleFileOptions;
    let tmp = zip_path.with_extension("zip.sensei-tmp");
    let mut m = manifest.clone();
    let result = (|| -> Result<()> {
        let f = std::fs::File::create(&tmp).with_context(|| format!("creating {}", tmp.display()))?;
        let mut z = zip::ZipWriter::new(std::io::BufWriter::new(f));
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut files = 0u64;
        let mut add = |z: &mut zip::ZipWriter<_>, src: &Path, name: String| -> Result<()> {
            z.start_file(name, opts)?;
            z.write_all(&std::fs::read(src).with_context(|| format!("reading {}", src.display()))?)?;
            files += 1;
            Ok(())
        };
        for (dir, prefix) in sources(root, m.include) {
            if !dir.is_dir() {
                continue;
            }
            for e in walkdir::WalkDir::new(&dir).sort_by_file_name() {
                let e = e?;
                if e.file_type().is_file() {
                    let rel = e.path().strip_prefix(&dir)?.to_string_lossy().replace('\\', "/");
                    add(&mut z, e.path(), format!("{prefix}/{rel}"))?;
                }
            }
        }
        let status = root.join("mods").join("mod-status.json");
        if status.is_file() {
            add(&mut z, &status, "mods/mod-status.json".into())?;
        }
        m.files = files;
        z.start_file("manifest.json", opts)?;
        z.write_all(&serde_json::to_vec_pretty(&m)?)?;
        z.finish()?.flush()?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, zip_path).or_else(|_| std::fs::copy(&tmp, zip_path).map(|_| ()).and_then(|_| std::fs::remove_file(&tmp)))?;
    Ok(m)
}

/// Creates a backup in [`backups_dir`]. Returns its path.
pub fn create(game: &GameInstall, label: &str, inc: Include) -> Result<PathBuf> {
    let root = profile_root(game)?;
    let created = util::now_string();
    let stamp = safe_name(&created.chars().take(19).collect::<String>());
    let mut path = backups_dir()?.join(format!("AoE2DE profile {stamp}.zip"));
    let mut n = 2;
    while path.exists() {
        path = backups_dir()?.join(format!("AoE2DE profile {stamp} ({n}).zip"));
        n += 1;
    }
    let m = Manifest {
        label: label.to_string(),
        created,
        build: game.build.clone(),
        account: root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        include: inc,
        files: 0,
    };
    create_from(&root, &path, &m)?;
    Ok(path)
}

/// Reads the manifest of a backup zip.
pub fn read_manifest(zip_path: &Path) -> Result<Manifest> {
    let f = std::fs::File::open(zip_path).with_context(|| format!("opening {}", zip_path.display()))?;
    let mut z = zip::ZipArchive::new(f).context("not a zip file")?;
    let mut e = z.by_name("manifest.json").context("not a SenseiDE profile backup (no manifest)")?;
    let mut s = String::new();
    e.read_to_string(&mut s)?;
    Ok(serde_json::from_str(&s)?)
}

/// Every backup in [`backups_dir`], newest first.
pub fn list() -> Result<Vec<BackupInfo>> {
    let mut v: Vec<BackupInfo> = std::fs::read_dir(backups_dir()?)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")))
        .filter_map(|p| {
            let manifest = read_manifest(&p).ok()?;
            let bytes = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            Some(BackupInfo { path: p, manifest, bytes })
        })
        .collect();
    v.sort_by(|a, b| b.manifest.created.cmp(&a.manifest.created));
    Ok(v)
}

/// The zip entry name as a relative path inside the profile folder, or `None` if it is not
/// one of the folders a backup may contain (or tries to leave the folder).
fn target_of(name: &str) -> Option<PathBuf> {
    let allowed = ["profile/", "savegame/", "mods/local/"];
    if !(allowed.iter().any(|a| name.starts_with(a)) || name == "mods/mod-status.json") || name.ends_with('/') {
        return None;
    }
    let p = PathBuf::from(name);
    p.components().all(|c| matches!(c, Component::Normal(_))).then_some(p)
}

/// Writes the files in `zip_path` into `root`. Returns how many files were written.
pub fn restore_into(zip_path: &Path, root: &Path) -> Result<u64> {
    let f = std::fs::File::open(zip_path).with_context(|| format!("opening {}", zip_path.display()))?;
    let mut z = zip::ZipArchive::new(f).context("not a zip file")?;
    if z.by_name("manifest.json").is_err() {
        bail!("not a SenseiDE profile backup (no manifest)");
    }
    let mut n = 0;
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        let Some(rel) = target_of(e.name()) else { continue };
        let mut bytes = Vec::with_capacity(e.size() as usize);
        e.read_to_end(&mut bytes)?;
        util::write_atomic(&root.join(rel), &bytes)?;
        n += 1;
    }
    Ok(n)
}

/// Restores a backup into the game's profile. The game must be closed. The current state is
/// saved first as a backup labelled "Before restore"; its path is returned with the count.
pub fn restore(game: &GameInstall, zip_path: &Path) -> Result<(u64, PathBuf)> {
    if GameInstall::is_running() {
        bail!("Close the game first: it rewrites these files when it exits.");
    }
    let m = read_manifest(zip_path)?;
    let root = profile_root(game)?;
    let safety = create(game, "Before restore", m.include)?;
    let n = restore_into(zip_path, &root)?;
    Ok((n, safety))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    #[test]
    fn round_trip() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("123");
        put(&root.join("profile").join("Player.nfp"), "player");
        put(&root.join("profile").join("Hotkeys").join("a.hkp"), "hk");
        put(&root.join("mods").join("mod-status.json"), "{}");
        put(&root.join("savegame").join("rec.aoe2record"), "rec");
        let zip = d.path().join("b.zip");
        let m = create_from(&root, &zip, &Manifest { label: "x".into(), include: Include { saves: false, local_mods: false }, ..Default::default() }).unwrap();
        assert_eq!(m.files, 3);
        assert_eq!(read_manifest(&zip).unwrap().label, "x");

        // Change and add files, then restore into the same folder.
        put(&root.join("profile").join("Player.nfp"), "changed");
        put(&root.join("profile").join("extra.txt"), "kept");
        assert_eq!(restore_into(&zip, &root).unwrap(), 3);
        assert_eq!(std::fs::read_to_string(root.join("profile").join("Player.nfp")).unwrap(), "player");
        assert_eq!(std::fs::read_to_string(root.join("profile").join("Hotkeys").join("a.hkp")).unwrap(), "hk");
        assert!(root.join("profile").join("extra.txt").exists());
    }

    #[test]
    fn saves_only_when_asked() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("1");
        put(&root.join("profile").join("p"), "p");
        put(&root.join("savegame").join("r.aoe2record"), "r");
        let zip = d.path().join("b.zip");
        let m = create_from(&root, &zip, &Manifest { include: Include { saves: true, local_mods: false }, ..Default::default() }).unwrap();
        assert_eq!(m.files, 2);
    }

    #[test]
    fn rejects_paths_outside() {
        assert!(target_of("profile/../../evil.exe").is_none());
        assert!(target_of("AoE2DE_s.exe").is_none());
        assert!(target_of("mods/subscribed/x/info.json").is_none());
        assert_eq!(target_of("profile/Player.nfp"), Some(PathBuf::from("profile/Player.nfp")));
        assert_eq!(target_of("mods/mod-status.json"), Some(PathBuf::from("mods/mod-status.json")));
    }
}
