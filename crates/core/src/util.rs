//! Small shared helpers: app data folder, atomic writes, hashing, wide strings, timestamps.

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// %APPDATA%\SenseiDE (created on demand).
pub fn app_dir() -> Result<PathBuf> {
    let base = dirs::config_dir().context("could not find %APPDATA%")?;
    let dir = base.join("SenseiDE");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

/// Write `bytes` to a temp file next to `path`, flush it, then rename it over `path`.
/// A crash leaves either the old file or the new one, never half a file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = parent.join(format!(".{name}.sensei-tmp"));
    {
        let mut f = std::fs::File::create(&tmp).with_context(|| format!("writing {}", tmp.display()))?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    // std::fs::rename uses MoveFileExW(MOVEFILE_REPLACE_EXISTING) on Windows.
    if let Err(e) = std::fs::rename(&tmp, path) {
        // Some setups (EFS-encrypted profiles, filter drivers, sandboxes) refuse the rename
        // with ERROR_NOT_SAME_DEVICE even inside one folder. Fall back to a plain copy.
        let copied = std::fs::copy(&tmp, path);
        let _ = std::fs::remove_file(&tmp);
        if copied.is_err() {
            return Err(e).with_context(|| format!("replacing {}", path.display()));
        }
    }
    Ok(())
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn sha256_file(path: &Path) -> Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).with_context(|| format!("reading {}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

/// Local time as RFC 3339 (UTC if the local offset is unknown).
pub fn now_string() -> String {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    now.format(&time::format_description::well_known::Rfc3339).unwrap_or_default()
}

/// Windows build number (e.g. 22631), from HKLM CurrentBuildNumber.
pub fn windows_build() -> Option<u32> {
    crate::reg::read_string(crate::reg::Hive::LocalMachine, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber")
        .ok()??
        .trim()
        .parse()
        .ok()
}

/// NUL-terminated UTF-16.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(crate) fn wide_path(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

/// The same path with each component's on-disk casing, without resolving symlinks or
/// junctions (Windows keys per-exe settings on the path the game is started from, which may be
/// a link such as steamapps\common\AoE2DE -> D:\Games\AoE2DE). Unknown parts are kept as-is.
pub fn canonical(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Prefix(px) => out.push(px.as_os_str().to_string_lossy().to_uppercase()),
            Component::RootDir => out.push("\\"),
            Component::Normal(name) => {
                let want = name.to_string_lossy();
                let real = std::fs::read_dir(&out).ok().and_then(|rd| {
                    rd.filter_map(|e| e.ok())
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .find(|n| n.eq_ignore_ascii_case(&want))
                });
                out.push(real.unwrap_or_else(|| want.into_owned()));
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Lowercase, backslashes, no `\\?\` prefix, no trailing slash: for prefix comparisons.
pub(crate) fn norm_path(p: &Path) -> String {
    let mut s = p.to_string_lossy().replace('/', "\\").to_lowercase();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        s = rest.to_string();
    }
    while s.ends_with('\\') && s.len() > 3 {
        s.pop();
    }
    s
}

/// True when `path` is `dir` or inside it.
pub(crate) fn path_within(path: &Path, dir: &Path) -> bool {
    let p = norm_path(path);
    let d = norm_path(dir);
    p == d || (p.starts_with(&d) && p.as_bytes().get(d.len()) == Some(&b'\\'))
}

/// Make a string safe to use as one folder name.
pub(crate) fn safe_component(s: &str) -> String {
    let out: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' })
        .collect();
    if out.is_empty() || out.chars().all(|c| c == '.') { "_".into() } else { out }
}

/// Total size of a file or folder tree.
pub(crate) fn tree_size(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

/// Recursively copy a folder (files and subfolders).
pub(crate) fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    for e in walkdir::WalkDir::new(from) {
        let e = e?;
        let rel = e.path().strip_prefix(from)?;
        let dst = to.join(rel);
        if e.file_type().is_dir() {
            std::fs::create_dir_all(&dst)?;
        } else if e.file_type().is_file() {
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::copy(e.path(), &dst).with_context(|| format!("copying {}", e.path().display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.txt");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }

    #[test]
    fn canonical_fixes_case_only() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("MixedCase").join("Sub")).unwrap();
        let base = canonical(d.path());
        let got = canonical(&base.join("mixedcase").join("SUB").join("missing.TXT"));
        assert_eq!(got, base.join("MixedCase").join("Sub").join("missing.TXT"));
    }

    #[test]
    fn within() {
        assert!(path_within(Path::new(r"C:\Games\AoE2DE\x.json"), Path::new("c:/games/aoe2de/")));
        assert!(!path_within(Path::new(r"C:\Games\AoE2DE2\x.json"), Path::new(r"C:\Games\AoE2DE")));
    }
}
