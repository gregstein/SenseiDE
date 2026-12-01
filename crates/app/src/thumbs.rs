//! Mod thumbnails. Each mod folder usually has a `thumbnail.jpg` / `.png` (the extension does
//! not always match the content, so images are decoded by content). Each one is downscaled
//! once and kept in memory, keyed by path and modified time, so rebuilding the model after an
//! action does not decode them again. Runs on the background executor (from `Engine::build`).

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// Stored size: 2x the 112x63 slot in the mods list.
const W: u32 = 224;
const H: u32 = 126;

type Key = (PathBuf, Option<SystemTime>);

fn cache() -> &'static Mutex<HashMap<Key, Option<Arc<gpui::Image>>>> {
    static C: OnceLock<Mutex<HashMap<Key, Option<Arc<gpui::Image>>>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// The thumbnail file in a mod folder: `thumbnail.*` first, then any `thumbnail*` image.
fn find(dir: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            name.starts_with("thumbnail") && [".jpg", ".jpeg", ".png"].iter().any(|x| name.ends_with(x))
        })
        .collect();
    found.sort_by_key(|p| p.file_stem().map(|s| s.len()).unwrap_or(usize::MAX));
    found.into_iter().next()
}

/// A centre-cropped 16:9 thumbnail for the mod in `dir`, or `None` if it has none.
pub fn for_mod(dir: &Path) -> Option<Arc<gpui::Image>> {
    let file = find(dir)?;
    let key = (file.clone(), std::fs::metadata(&file).and_then(|m| m.modified()).ok());
    if let Some(hit) = cache().lock().ok()?.get(&key) {
        return hit.clone();
    }
    let made = make(&file);
    if let Ok(mut c) = cache().lock() {
        c.insert(key, made.clone());
    }
    made
}

fn make(file: &Path) -> Option<Arc<gpui::Image>> {
    let bytes = std::fs::read(file).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let out = img.resize_to_fill(W, H, image::imageops::FilterType::Triangle).to_rgb8();
    let mut png = Vec::new();
    out.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, png)))
}
