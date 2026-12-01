//! Fonts and the one picture in the window: the game's own main-menu painting, shown in the
//! banner at the top of every page once the game is linked.
//!
//! The painting is read at runtime from the user's install (`resources\_common\wpfg`); it is
//! never copied into the repo or the binary, and SenseiDE never writes into the game folder.
//! A downscaled copy is cached as JPEG under `%APPDATA%\SenseiDE\skin\<build>-v2\`, so later
//! starts read one small file. Without it the banner is a flat indigo field.

use crate::theme::Theme;
use gpui::{div, img, prelude::*, AnyElement, Image, ObjectFit, StyledImage};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub type Pic = Arc<Image>;

/// Bump when the processing below changes, so old caches are not reused.
const CACHE_VERSION: u32 = 2;
/// Widest the cached painting needs to be (the banner spans the content column).
const MAX_W: u32 = 1800;

/// Art read from the install. Only the banner painting is used.
#[derive(Default)]
pub struct GameArt {
    banner: Option<Pic>,
}

/// The active skin. `Copy` so it can live in the theme; the art is leaked once per load
/// (a relink is rare, and the picture is small).
#[derive(Clone, Copy)]
pub struct Skin {
    pub art: Option<&'static GameArt>,
    /// Page titles.
    pub title: &'static str,
    /// Everything else.
    pub body: &'static str,
}

impl Skin {
    /// Fonts only, no art: used until a game folder is linked, and with `--no-game-art`.
    pub fn template(cx: &gpui::App) -> Self {
        let names = cx.text_system().all_font_names();
        let has = |n: &str| names.iter().any(|f| f.eq_ignore_ascii_case(n));
        let pick = |list: &[&'static str]| list.iter().copied().find(|n| has(n)).unwrap_or("Segoe UI");
        Skin {
            art: None,
            title: pick(&["Segoe UI Variable Display", "Segoe UI Variable", "Segoe UI"]),
            body: pick(&["Segoe UI Variable Text", "Segoe UI Variable", "Segoe UI"]),
        }
    }

    pub fn game(&self) -> bool {
        self.art.is_some_and(|a| a.banner.is_some())
    }
}

/// `<game dir>\resources\_common\wpfg`.
pub fn wpfg(game_dir: &Path) -> PathBuf {
    game_dir.join("resources").join("_common").join("wpfg")
}

impl GameArt {
    /// Loads (or reads from the cache) the banner painting. Never fails: a missing file
    /// leaves the flat field.
    pub fn load(game_dir: &Path, build: &str) -> GameArt {
        let cache = std::env::var_os("APPDATA").map(|a| {
            let safe: String = build.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '_' }).collect();
            PathBuf::from(a).join("SenseiDE").join("skin").join(format!("{safe}-v{CACHE_VERSION}"))
        });
        let cached = cache.as_ref().map(|d| d.join("banner.jpg"));
        if let Some(bytes) = cached.as_ref().and_then(|p| std::fs::read(p).ok()) {
            return GameArt { banner: Some(Arc::new(Image::from_bytes(gpui::ImageFormat::Jpeg, bytes))) };
        }
        let src = wpfg(game_dir).join("resources").join("mainmenu").join("mainmenu_bg.jpg");
        let Some(src) = image::open(src).ok().map(|i| i.to_rgb8()) else { return GameArt::default() };
        let img = if src.width() > MAX_W {
            let h = (src.height() as u64 * MAX_W as u64 / src.width() as u64).max(1) as u32;
            image::imageops::resize(&src, MAX_W, h, image::imageops::FilterType::Triangle)
        } else {
            src
        };
        let mut bytes = Vec::new();
        if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 86).encode_image(&img).is_err() {
            return GameArt::default();
        }
        if let (Some(dir), Some(file)) = (&cache, &cached) {
            if std::fs::create_dir_all(dir).is_ok() {
                let _ = std::fs::write(file, &bytes);
            }
        }
        GameArt { banner: Some(Arc::new(Image::from_bytes(gpui::ImageFormat::Jpeg, bytes))) }
    }

    pub fn usable(&self) -> bool {
        self.banner.is_some()
    }
}

/// The banner ground: the painting under one flat indigo scrim so the text on it reads, or
/// the plain indigo field.
pub fn banner_ground(t: &Theme) -> AnyElement {
    match t.skin.art.and_then(|a| a.banner.as_ref()) {
        Some(p) => div()
            .absolute()
            .inset_0()
            .bg(t.field)
            .overflow_hidden()
            .child(img(p.clone()).absolute().inset_0().size_full().object_fit(ObjectFit::Cover))
            .child(div().absolute().inset_0().bg(t.field.opacity(0.55)))
            .into_any_element(),
        None => div().absolute().inset_0().bg(t.field).into_any_element(),
    }
}
