//! Player.nfp / AdditionalOptions.aop (raw DEFLATE, no zlib header) + hotkey profiles.
//!
//! Decompressed layouts (checked against real files, game build 101.103.57257.0):
//! * `AdditionalOptions.aop`: a sequence of fixed 255-byte records, each an ASCII
//!   `"<Name>:<int>"` padded with NULs (e.g. 166 records = 42 330 bytes). The first record is
//!   `CheckNumberOfOptions:<n>`. Edits replace one record in place, so the size never changes.
//! * `Player.nfp`: a 24-byte header (f32 version 7.8, f32, u32 x4), then at offset 24 a
//!   255-byte NUL-padded ASCII field holding the active hotkey file name (e.g. `GregStein.hkp`),
//!   followed by binary data (u32 values at offset 279...). Writes touch only that field.
//!
//! Never touches Steam's cloud folders; every write is refused while AoE2DE_s.exe runs.

use crate::game::check_writable;
use crate::{util, GameInstall, Journal};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const AOP_FILE: &str = "AdditionalOptions.aop";
pub const NFP_FILE: &str = "Player.nfp";
pub const AOP_RECORD: usize = 255;
pub const NFP_NAME_OFFSET: usize = 24;
pub const NFP_NAME_LEN: usize = 255;
/// Journal id for hotkey profile switches (backs up Player.nfp).
pub const HOTKEYS_TWEAK: &str = "profile_hotkeys";
pub const AOP_TWEAK_PREFIX: &str = "aop/";
pub(crate) const AOP_NOTE: &str = "aop_option";

// ---- DEFLATE ----------------------------------------------------------------------------------

pub fn inflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::DeflateDecoder::new(data).read_to_end(&mut out).context("not a raw DEFLATE stream")?;
    Ok(out)
}

pub fn deflate(raw: &[u8]) -> Result<Vec<u8>> {
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(raw)?;
    Ok(e.finish()?)
}

pub fn read_raw(path: &Path) -> Result<Vec<u8>> {
    inflate(&std::fs::read(path).with_context(|| format!("reading {}", path.display()))?)
}

/// Compress and replace atomically. Refused while the game runs.
pub fn write_raw(path: &Path, raw: &[u8]) -> Result<()> {
    check_writable(path)?;
    let data = deflate(raw)?;
    // Paranoia: never write something that does not read back identically.
    if inflate(&data)? != raw {
        bail!("compression self-check failed");
    }
    util::write_atomic(path, &data)
}

fn profile_files(game: &GameInstall) -> Result<PathBuf> {
    let p = game.profile_files().context("No AoE2 profile folder found. Start the game once.")?;
    if !p.is_dir() {
        bail!("{} not found", p.display());
    }
    Ok(p)
}

// ---- AdditionalOptions.aop ------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Aop {
    records: Vec<Vec<u8>>,
}

fn record_text(r: &[u8]) -> String {
    let end = r.iter().position(|&b| b == 0).unwrap_or(r.len());
    String::from_utf8_lossy(&r[..end]).into_owned()
}

impl Aop {
    pub fn parse(raw: &[u8]) -> Result<Aop> {
        if raw.is_empty() || !raw.len().is_multiple_of(AOP_RECORD) {
            bail!("AdditionalOptions.aop has an unexpected size ({} bytes)", raw.len());
        }
        Ok(Aop { records: raw.chunks(AOP_RECORD).map(<[u8]>::to_vec).collect() })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.records.concat()
    }

    /// All (name, value) pairs in file order; records without ':' are skipped.
    pub fn entries(&self) -> Vec<(String, String)> {
        self.records
            .iter()
            .filter_map(|r| record_text(r).rsplit_once(':').map(|(k, v)| (k.to_string(), v.to_string())))
            .collect()
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.records.iter().position(|r| record_text(r).rsplit_once(':').is_some_and(|(k, _)| k == name))
    }

    /// Exact (case-sensitive) key match.
    pub fn get(&self, name: &str) -> Option<i64> {
        let i = self.find(name)?;
        record_text(&self.records[i]).rsplit_once(':')?.1.trim().parse().ok()
    }

    /// Rewrite one existing record in place. Unknown keys are refused (never appended).
    pub fn set(&mut self, name: &str, value: i64) -> Result<()> {
        let Some(i) = self.find(name) else { bail!("option \"{name}\" not found in AdditionalOptions.aop") };
        let text = format!("{name}:{value}");
        if text.len() >= AOP_RECORD || !text.is_ascii() {
            bail!("option \"{name}\" is too long");
        }
        let mut rec = vec![0u8; AOP_RECORD];
        rec[..text.len()].copy_from_slice(text.as_bytes());
        self.records[i] = rec;
        Ok(())
    }
}

/// The options SenseiDE exposes (quality of life, not performance).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AopOption {
    ZoomToCursor,
    DefaultZoom,
    HealthBarVisibility,
    HealthBars,
    VillagerDoubleClick,
    ClickDragScrollButton,
    ShiftAppendGroups,
    /// Confirmation before deleting a castle / town center ("Deleting Objects Warnings").
    DeleteConfirmation,
}

impl AopOption {
    pub const ALL: [AopOption; 8] = [
        AopOption::ZoomToCursor,
        AopOption::DefaultZoom,
        AopOption::HealthBarVisibility,
        AopOption::HealthBars,
        AopOption::VillagerDoubleClick,
        AopOption::ClickDragScrollButton,
        AopOption::ShiftAppendGroups,
        AopOption::DeleteConfirmation,
    ];

    /// Exact record name in the file.
    pub fn key(self) -> &'static str {
        match self {
            AopOption::ZoomToCursor => "ZoomToCursor",
            AopOption::DefaultZoom => "Default Zoom",
            AopOption::HealthBarVisibility => "Health Bar Visibility",
            AopOption::HealthBars => "Health Bars",
            AopOption::VillagerDoubleClick => "VillagerDoubleClick",
            AopOption::ClickDragScrollButton => "Click Drag Scroll Button",
            AopOption::ShiftAppendGroups => "ShiftAppendGroups",
            AopOption::DeleteConfirmation => "Deleting Objects Warnings",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            AopOption::ZoomToCursor => "Zoom toward the cursor",
            AopOption::DefaultZoom => "Default zoom level",
            AopOption::HealthBarVisibility => "Health bar visibility",
            AopOption::HealthBars => "Health bars",
            AopOption::VillagerDoubleClick => "Double-click selects all villagers",
            AopOption::ClickDragScrollButton => "Drag-scroll with the mouse button",
            AopOption::ShiftAppendGroups => "Shift adds to control groups",
            AopOption::DeleteConfirmation => "Confirm before deleting a castle or town center",
        }
    }

    /// (min, max). 0/1 options are toggles.
    pub fn range(self) -> (i64, i64) {
        match self {
            AopOption::DefaultZoom => (0, 100),
            AopOption::HealthBarVisibility => (0, 2),
            _ => (0, 1),
        }
    }

    pub fn is_toggle(self) -> bool {
        self.range() == (0, 1)
    }
}

pub fn aop_path(game: &GameInstall) -> Result<PathBuf> {
    Ok(profile_files(game)?.join(AOP_FILE))
}

/// Current value of every exposed option (`None` if the file lacks it).
pub fn read_options(game: &GameInstall) -> Result<Vec<(AopOption, Option<i64>)>> {
    let aop = Aop::parse(&read_raw(&aop_path(game)?)?)?;
    Ok(AopOption::ALL.iter().map(|o| (*o, aop.get(o.key()))).collect())
}

#[derive(Serialize, Deserialize)]
struct AopNote {
    path: PathBuf,
    key: String,
    original: i64,
}

/// Change one option. The original value is journaled (`aop/<key>`) the first time.
pub fn set_option(game: &GameInstall, journal: &mut Journal, opt: AopOption, value: i64) -> Result<()> {
    set_option_at(&aop_path(game)?, &game.build, journal, opt, value)
}

pub(crate) fn set_option_at(path: &Path, build: &str, journal: &mut Journal, opt: AopOption, value: i64) -> Result<()> {
    let (min, max) = opt.range();
    if !(min..=max).contains(&value) {
        bail!("{} must be between {min} and {max}", opt.title());
    }
    set_key_at(path, build, journal, &format!("{AOP_TWEAK_PREFIX}{}", opt.key()), opt.key(), value)
}

/// Set any existing .aop record, journaling its original value under `journal_id` once.
/// Refused while the game runs.
pub fn set_key(game: &GameInstall, journal: &mut Journal, journal_id: &str, key: &str, value: i64) -> Result<()> {
    set_key_at(&aop_path(game)?, &game.build, journal, journal_id, key, value)
}

pub(crate) fn set_key_at(path: &Path, build: &str, journal: &mut Journal, journal_id: &str, key: &str, value: i64) -> Result<()> {
    check_writable(path)?;
    let mut aop = Aop::parse(&read_raw(path)?)?;
    let Some(original) = aop.get(key) else { bail!("option \"{key}\" not found; start the game once") };
    let note = AopNote { path: path.to_path_buf(), key: key.into(), original };
    journal.remember_note(journal_id, build, AOP_NOTE, &serde_json::to_string(&note)?)?;
    aop.set(key, value)?;
    write_raw(path, &aop.to_bytes())
}

/// Set an existing .aop record without journaling (see [`crate::Tweak::reset`]).
pub fn set_key_unjournaled(game: &GameInstall, key: &str, value: i64) -> Result<()> {
    let path = aop_path(game)?;
    check_writable(&path)?;
    let mut aop = Aop::parse(&read_raw(&path)?)?;
    if aop.get(key).is_none() {
        bail!("option \"{key}\" not found; start the game once");
    }
    aop.set(key, value)?;
    write_raw(&path, &aop.to_bytes())
}

/// Current value of any record (`None` if absent).
pub fn get_key(game: &GameInstall, key: &str) -> Result<Option<i64>> {
    Ok(Aop::parse(&read_raw(&aop_path(game)?)?)?.get(key))
}

/// Put one option back to what it was before SenseiDE changed it.
pub fn revert_option(journal: &mut Journal, opt: AopOption) -> Result<()> {
    journal.restore(&format!("{AOP_TWEAK_PREFIX}{}", opt.key()))
}

/// Journal hook: write the original value back into the .aop (only that record).
pub(crate) fn restore_option_note(value: &str) -> Result<()> {
    let n: AopNote = serde_json::from_str(value)?;
    if !n.path.is_file() {
        return Ok(());
    }
    check_writable(&n.path)?;
    let mut aop = Aop::parse(&read_raw(&n.path)?)?;
    if aop.get(&n.key).is_none() {
        return Ok(());
    }
    aop.set(&n.key, n.original)?;
    write_raw(&n.path, &aop.to_bytes())
}

// ---- Player.nfp / hotkeys ---------------------------------------------------------------------

/// Active hotkey file name stored in a decompressed Player.nfp.
pub fn nfp_hotkey_name(raw: &[u8]) -> Result<String> {
    let field = raw.get(NFP_NAME_OFFSET..NFP_NAME_OFFSET + NFP_NAME_LEN).context("Player.nfp is too short")?;
    Ok(record_text(field))
}

/// Replace the hotkey file name in place. Only the 255-byte field changes; names that do not
/// fit (254 bytes + NUL) or are not plain ASCII are refused.
pub fn nfp_set_hotkey_name(raw: &mut [u8], name: &str) -> Result<()> {
    if raw.len() < NFP_NAME_OFFSET + NFP_NAME_LEN {
        bail!("Player.nfp is too short");
    }
    if name.is_empty() || name.len() >= NFP_NAME_LEN || !name.is_ascii() || name.bytes().any(|b| b < 0x20) {
        bail!("hotkey file name \"{name}\" cannot be stored (ASCII, under {NFP_NAME_LEN} characters)");
    }
    let field = &mut raw[NFP_NAME_OFFSET..NFP_NAME_OFFSET + NFP_NAME_LEN];
    field.fill(0);
    field[..name.len()].copy_from_slice(name.as_bytes());
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct HotkeyProfile {
    /// Display name (file stem).
    pub name: String,
    /// File name as stored in Player.nfp, e.g. "GregStein.hkp".
    pub file: String,
    pub path: PathBuf,
    pub active: bool,
}

fn is_hotkey_file(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("hki") || e.eq_ignore_ascii_case("hkp"))
}

pub fn list_hotkeys(game: &GameInstall) -> Result<Vec<HotkeyProfile>> {
    let dir = profile_files(game)?;
    let active = active_hotkeys(game).ok().flatten();
    let mut out: Vec<HotkeyProfile> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()) && is_hotkey_file(&e.path()))
        .map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            HotkeyProfile {
                name: e.path().file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                active: active.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&file)),
                path: e.path(),
                file,
            }
        })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

pub fn active_hotkeys(game: &GameInstall) -> Result<Option<String>> {
    let nfp = profile_files(game)?.join(NFP_FILE);
    if !nfp.is_file() {
        return Ok(None);
    }
    let name = nfp_hotkey_name(&read_raw(&nfp)?)?;
    Ok((!name.is_empty()).then_some(name))
}

/// Make `file` (a .hki/.hkp in the profile folder) the active hotkey profile.
/// Player.nfp is backed up once (undo: `journal.restore(HOTKEYS_TWEAK)`).
pub fn set_active_hotkeys(game: &GameInstall, journal: &mut Journal, file: &str) -> Result<()> {
    let dir = profile_files(game)?;
    if Path::new(file).file_name().is_none_or(|n| n != file) || !is_hotkey_file(Path::new(file)) || !dir.join(file).is_file() {
        bail!("{file} is not a hotkey file in the profile folder");
    }
    let nfp = dir.join(NFP_FILE);
    check_writable(&nfp)?;
    let mut raw = read_raw(&nfp)?;
    nfp_set_hotkey_name(&mut raw, file)?;
    journal.remember_file(HOTKEYS_TWEAK, &game.build, &nfp)?;
    write_raw(&nfp, &raw)
}

/// Copy a .hki/.hkp into the profile folder (never overwriting; " (2)" etc. is added).
/// Returns the new file name. Journaled as `hotkeys_import/<file>` (undo deletes the copy).
pub fn import_hotkeys(game: &GameInstall, journal: &mut Journal, src: &Path) -> Result<String> {
    if !is_hotkey_file(src) {
        bail!("choose a .hki or .hkp hotkey file");
    }
    let bytes = std::fs::read(src).with_context(|| format!("reading {}", src.display()))?;
    inflate(&bytes).context("this does not look like an AoE2 hotkey file")?;
    let dir = profile_files(game)?;
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Imported".into());
    let ext = src.extension().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let mut name = format!("{stem}.{ext}");
    let mut n = 2;
    while dir.join(&name).exists() {
        name = format!("{stem} ({n}).{ext}");
        n += 1;
    }
    if !name.is_ascii() || name.len() >= NFP_NAME_LEN {
        bail!("rename the file to a short plain-ASCII name first");
    }
    let dst = dir.join(&name);
    check_writable(&dst)?;
    journal.remember_file(&format!("hotkeys_import/{name}"), &game.build, &dst)?;
    util::write_atomic(&dst, &bytes)?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: &str = r"C:\Users\shock\Games\Age of Empires 2 DE\76561198286982586\profile";

    /// Copy a real profile file into a tempdir (read-only use of the original). None if absent.
    fn real_copy(name: &str, d: &Path) -> Option<PathBuf> {
        let src = Path::new(REAL).join(name);
        let dst = d.join(name);
        std::fs::copy(&src, &dst).ok()?;
        Some(dst)
    }

    fn synthetic_aop() -> Vec<u8> {
        let mut raw = Vec::new();
        for t in ["CheckNumberOfOptions:3", "Health Bar Visibility:2", "Health Bars:1", "Deleting Objects Warnings:1", "Default Zoom:58", "Green Health Bars:1"] {
            let mut r = vec![0u8; AOP_RECORD];
            r[..t.len()].copy_from_slice(t.as_bytes());
            raw.extend(r);
        }
        raw
    }

    #[test]
    fn deflate_round_trip_real_files() {
        let d = tempfile::tempdir().unwrap();
        for name in [AOP_FILE, NFP_FILE] {
            let Some(p) = real_copy(name, d.path()) else { continue };
            let raw = read_raw(&p).unwrap();
            assert!(raw.len() > 1000);
            assert_eq!(inflate(&deflate(&raw).unwrap()).unwrap(), raw);
            write_raw(&p, &raw).unwrap();
            assert_eq!(read_raw(&p).unwrap(), raw);
        }
        let raw = synthetic_aop();
        assert_eq!(inflate(&deflate(&raw).unwrap()).unwrap(), raw);
    }

    #[test]
    fn real_aop_structure_and_edit() {
        let d = tempfile::tempdir().unwrap();
        let Some(p) = real_copy(AOP_FILE, d.path()) else { return };
        let raw = read_raw(&p).unwrap();
        assert_eq!(raw.len() % AOP_RECORD, 0);
        let mut aop = Aop::parse(&raw).unwrap();
        assert!(aop.entries()[0].0 == "CheckNumberOfOptions");
        for o in AopOption::ALL {
            assert!(aop.get(o.key()).is_some(), "{} missing", o.key());
        }
        let zoom = aop.get("Default Zoom").unwrap();
        aop.set("Default Zoom", if zoom == 40 { 41 } else { 40 }).unwrap();
        let out = aop.to_bytes();
        assert_eq!(out.len(), raw.len());
        let diff: Vec<usize> = (0..raw.len()).filter(|&i| raw[i] != out[i]).collect();
        let rec = diff[0] / AOP_RECORD;
        assert!(diff.iter().all(|&i| i / AOP_RECORD == rec), "only one record changes");
    }

    #[test]
    fn aop_exact_keys() {
        let mut aop = Aop::parse(&synthetic_aop()).unwrap();
        // "Health Bars" must not match "Green Health Bars" or "Health Bar Visibility".
        assert_eq!(aop.get("Health Bars"), Some(1));
        aop.set("Health Bars", 0).unwrap();
        assert_eq!(aop.get("Green Health Bars"), Some(1));
        assert_eq!(aop.get("Health Bar Visibility"), Some(2));
        assert_eq!(aop.get("Health Bars"), Some(0));
        assert_eq!(aop.get("ings"), None);
        assert!(aop.set("Nope", 1).is_err());
        aop.set("Default Zoom", -12345).unwrap();
        assert_eq!(aop.get("Default Zoom"), Some(-12345));
        assert!(Aop::parse(&[0u8; 300]).is_err());
    }

    #[test]
    fn aop_option_journaled() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(AOP_FILE);
        std::fs::write(&p, deflate(&synthetic_aop()).unwrap()).unwrap();
        let mut j = Journal::open(Some(d.path().join("app"))).unwrap();
        set_option_at(&p, "b", &mut j, AopOption::DeleteConfirmation, 0).unwrap();
        set_option_at(&p, "b", &mut j, AopOption::DefaultZoom, 80).unwrap();
        set_option_at(&p, "b", &mut j, AopOption::DefaultZoom, 90).unwrap();
        assert!(set_option_at(&p, "b", &mut j, AopOption::DefaultZoom, 900).is_err());
        let aop = Aop::parse(&read_raw(&p).unwrap()).unwrap();
        assert_eq!((aop.get("Deleting Objects Warnings"), aop.get("Default Zoom")), (Some(0), Some(90)));
        revert_option(&mut j, AopOption::DefaultZoom).unwrap();
        let aop = Aop::parse(&read_raw(&p).unwrap()).unwrap();
        assert_eq!((aop.get("Deleting Objects Warnings"), aop.get("Default Zoom")), (Some(0), Some(58)));
        j.restore_all().unwrap();
        assert_eq!(read_raw(&p).unwrap(), synthetic_aop());
    }

    #[test]
    fn nfp_name_field_is_length_safe() {
        let d = tempfile::tempdir().unwrap();
        let raw = match real_copy(NFP_FILE, d.path()) {
            Some(p) => read_raw(&p).unwrap(),
            None => {
                let mut r = vec![0u8; 600];
                r[24..37].copy_from_slice(b"GregStein.hkp");
                r[279..300].fill(7);
                r
            }
        };
        let name = nfp_hotkey_name(&raw).unwrap();
        assert!(name.ends_with(".hkp") || name.ends_with(".hki"), "{name}");
        // Everything outside the field must stay byte-identical.
        for new in ["A.hki", "A much longer hotkey profile name than before.hkp"] {
            let mut r = raw.clone();
            nfp_set_hotkey_name(&mut r, new).unwrap();
            assert_eq!(nfp_hotkey_name(&r).unwrap(), new);
            assert_eq!(r.len(), raw.len());
            assert_eq!(r[..NFP_NAME_OFFSET], raw[..NFP_NAME_OFFSET]);
            assert_eq!(r[NFP_NAME_OFFSET + NFP_NAME_LEN..], raw[NFP_NAME_OFFSET + NFP_NAME_LEN..]);
        }
        let mut r = raw.clone();
        assert!(nfp_set_hotkey_name(&mut r, &"x".repeat(255)).is_err());
        assert!(nfp_set_hotkey_name(&mut r, "café.hkp").is_err());
        assert_eq!(r, raw);
    }

    #[test]
    fn hotkeys_switch_and_import() {
        let d = tempfile::tempdir().unwrap();
        let prof = d.path().join("7656").join("profile");
        std::fs::create_dir_all(&prof).unwrap();
        let mut nfp = vec![0u8; 400];
        nfp[24..37].copy_from_slice(b"GregStein.hkp");
        std::fs::write(prof.join(NFP_FILE), deflate(&nfp).unwrap()).unwrap();
        std::fs::write(prof.join("GregStein.hkp"), deflate(b"hk1").unwrap()).unwrap();
        std::fs::write(prof.join("TheViper.hki"), deflate(b"hk2").unwrap()).unwrap();
        let g = GameInstall { dir: d.path().join("game"), profile_dir: Some(d.path().join("7656")), steam_id: None, build: "b".into(), steam_dir: None, source: crate::game::Source::Manual };
        let mut j = Journal::open(Some(d.path().join("app"))).unwrap();

        let l = list_hotkeys(&g).unwrap();
        assert_eq!(l.iter().map(|h| (h.file.as_str(), h.active)).collect::<Vec<_>>(), vec![("GregStein.hkp", true), ("TheViper.hki", false)]);
        set_active_hotkeys(&g, &mut j, "TheViper.hki").unwrap();
        assert_eq!(active_hotkeys(&g).unwrap().as_deref(), Some("TheViper.hki"));
        assert!(set_active_hotkeys(&g, &mut j, "..\\x.hki").is_err());

        let ext = d.path().join("Pro.hki");
        std::fs::write(&ext, deflate(b"hk3").unwrap()).unwrap();
        assert_eq!(import_hotkeys(&g, &mut j, &ext).unwrap(), "Pro.hki");
        assert_eq!(import_hotkeys(&g, &mut j, &ext).unwrap(), "Pro (2).hki");
        std::fs::write(d.path().join("bad.hki"), b"not deflate at all \xff\xff\xff").unwrap();
        let _ = import_hotkeys(&g, &mut j, &d.path().join("bad.hki"));

        j.restore(HOTKEYS_TWEAK).unwrap();
        assert_eq!(active_hotkeys(&g).unwrap().as_deref(), Some("GregStein.hkp"));
        j.restore_all().unwrap();
        assert!(!prof.join("Pro.hki").exists() && !prof.join("Pro (2).hki").exists());
    }
}
