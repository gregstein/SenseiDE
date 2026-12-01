//! Phosphor icons (MIT, see assets/icons/LICENSE-phosphor.txt) and the SenseiDE logo, served
//! to GPUI by one asset source. GPUI paints an SVG in the element's text colour, so an icon
//! takes its colour from the theme. Names ending in `-fill` are the solid cut, used for the
//! selected rail item.

use gpui::{prelude::*, px, svg, AssetSource, Hsla, SharedString, Svg};
use std::borrow::Cow;

const ICONS: &[(&str, &str)] = &[
    ("arrow-counter-clockwise-fill", include_str!("../assets/icons/arrow-counter-clockwise-fill.svg")),
    ("arrow-counter-clockwise", include_str!("../assets/icons/arrow-counter-clockwise.svg")),
    ("arrow-square-out-fill", include_str!("../assets/icons/arrow-square-out-fill.svg")),
    ("arrow-square-out", include_str!("../assets/icons/arrow-square-out.svg")),
    ("arrows-clockwise-fill", include_str!("../assets/icons/arrows-clockwise-fill.svg")),
    ("arrows-clockwise", include_str!("../assets/icons/arrows-clockwise.svg")),
    ("arrows-in-fill", include_str!("../assets/icons/arrows-in-fill.svg")),
    ("arrows-in", include_str!("../assets/icons/arrows-in.svg")),
    ("pulse-fill", include_str!("../assets/icons/pulse-fill.svg")),
    ("pulse", include_str!("../assets/icons/pulse.svg")),
    ("cell-signal-fill", include_str!("../assets/icons/cell-signal-fill.svg")),
    ("cell-signal", include_str!("../assets/icons/cell-signal.svg")),
    ("broom-fill", include_str!("../assets/icons/broom-fill.svg")),
    ("broom", include_str!("../assets/icons/broom.svg")),
    ("caret-down-fill", include_str!("../assets/icons/caret-down-fill.svg")),
    ("caret-down", include_str!("../assets/icons/caret-down.svg")),
    ("chart-bar-fill", include_str!("../assets/icons/chart-bar-fill.svg")),
    ("chart-bar", include_str!("../assets/icons/chart-bar.svg")),
    ("check-circle-fill", include_str!("../assets/icons/check-circle-fill.svg")),
    ("check-circle", include_str!("../assets/icons/check-circle.svg")),
    ("check-fill", include_str!("../assets/icons/check-fill.svg")),
    ("check", include_str!("../assets/icons/check.svg")),
    ("clock-counter-clockwise-fill", include_str!("../assets/icons/clock-counter-clockwise-fill.svg")),
    ("clock-counter-clockwise", include_str!("../assets/icons/clock-counter-clockwise.svg")),
    ("copy-fill", include_str!("../assets/icons/copy-fill.svg")),
    ("copy", include_str!("../assets/icons/copy.svg")),
    ("cpu-fill", include_str!("../assets/icons/cpu-fill.svg")),
    ("cpu", include_str!("../assets/icons/cpu.svg")),
    ("cursor-fill", include_str!("../assets/icons/cursor-fill.svg")),
    ("cursor", include_str!("../assets/icons/cursor.svg")),
    ("drop-fill", include_str!("../assets/icons/drop-fill.svg")),
    ("drop", include_str!("../assets/icons/drop.svg")),
    ("export-fill", include_str!("../assets/icons/export-fill.svg")),
    ("export", include_str!("../assets/icons/export.svg")),
    ("eye-slash-fill", include_str!("../assets/icons/eye-slash-fill.svg")),
    ("eye-slash", include_str!("../assets/icons/eye-slash.svg")),
    ("film-strip-fill", include_str!("../assets/icons/film-strip-fill.svg")),
    ("film-strip", include_str!("../assets/icons/film-strip.svg")),
    ("flame-fill", include_str!("../assets/icons/flame-fill.svg")),
    ("flame", include_str!("../assets/icons/flame.svg")),
    ("folder-fill", include_str!("../assets/icons/folder-fill.svg")),
    ("folder-open-fill", include_str!("../assets/icons/folder-open-fill.svg")),
    ("folder-open", include_str!("../assets/icons/folder-open.svg")),
    ("folder", include_str!("../assets/icons/folder.svg")),
    ("frame-corners-fill", include_str!("../assets/icons/frame-corners-fill.svg")),
    ("frame-corners", include_str!("../assets/icons/frame-corners.svg")),
    ("game-controller-fill", include_str!("../assets/icons/game-controller-fill.svg")),
    ("game-controller", include_str!("../assets/icons/game-controller.svg")),
    ("gauge-fill", include_str!("../assets/icons/gauge-fill.svg")),
    ("gauge", include_str!("../assets/icons/gauge.svg")),
    ("gear-fill", include_str!("../assets/icons/gear-fill.svg")),
    ("gear", include_str!("../assets/icons/gear.svg")),
    ("hard-drives-fill", include_str!("../assets/icons/hard-drives-fill.svg")),
    ("hard-drives", include_str!("../assets/icons/hard-drives.svg")),
    ("image-fill", include_str!("../assets/icons/image-fill.svg")),
    ("image", include_str!("../assets/icons/image.svg")),
    ("info-fill", include_str!("../assets/icons/info-fill.svg")),
    ("info", include_str!("../assets/icons/info.svg")),
    ("keyboard-fill", include_str!("../assets/icons/keyboard-fill.svg")),
    ("keyboard", include_str!("../assets/icons/keyboard.svg")),
    ("lightning-fill", include_str!("../assets/icons/lightning-fill.svg")),
    ("lightning", include_str!("../assets/icons/lightning.svg")),
    ("magnifying-glass-fill", include_str!("../assets/icons/magnifying-glass-fill.svg")),
    ("magnifying-glass", include_str!("../assets/icons/magnifying-glass.svg")),
    ("minus-fill", include_str!("../assets/icons/minus-fill.svg")),
    ("minus", include_str!("../assets/icons/minus.svg")),
    ("monitor-fill", include_str!("../assets/icons/monitor-fill.svg")),
    ("monitor", include_str!("../assets/icons/monitor.svg")),
    ("moon-fill", include_str!("../assets/icons/moon-fill.svg")),
    ("moon", include_str!("../assets/icons/moon.svg")),
    ("play-fill", include_str!("../assets/icons/play-fill.svg")),
    ("play", include_str!("../assets/icons/play.svg")),
    ("power-fill", include_str!("../assets/icons/power-fill.svg")),
    ("power", include_str!("../assets/icons/power.svg")),
    ("puzzle-piece-fill", include_str!("../assets/icons/puzzle-piece-fill.svg")),
    ("puzzle-piece", include_str!("../assets/icons/puzzle-piece.svg")),
    ("rocket-fill", include_str!("../assets/icons/rocket-fill.svg")),
    ("rocket", include_str!("../assets/icons/rocket.svg")),
    ("shield-check-fill", include_str!("../assets/icons/shield-check-fill.svg")),
    ("shield-check", include_str!("../assets/icons/shield-check.svg")),
    ("shield-fill", include_str!("../assets/icons/shield-fill.svg")),
    ("shield", include_str!("../assets/icons/shield.svg")),
    ("sliders-fill", include_str!("../assets/icons/sliders-fill.svg")),
    ("sliders", include_str!("../assets/icons/sliders.svg")),
    ("sparkle-fill", include_str!("../assets/icons/sparkle-fill.svg")),
    ("sparkle", include_str!("../assets/icons/sparkle.svg")),
    ("speaker-high-fill", include_str!("../assets/icons/speaker-high-fill.svg")),
    ("speaker-high", include_str!("../assets/icons/speaker-high.svg")),
    ("square-fill", include_str!("../assets/icons/square-fill.svg")),
    ("square", include_str!("../assets/icons/square.svg")),
    ("stack-fill", include_str!("../assets/icons/stack-fill.svg")),
    ("stack", include_str!("../assets/icons/stack.svg")),
    ("stop-fill", include_str!("../assets/icons/stop-fill.svg")),
    ("stop", include_str!("../assets/icons/stop.svg")),
    ("sun-fill", include_str!("../assets/icons/sun-fill.svg")),
    ("sun", include_str!("../assets/icons/sun.svg")),
    ("timer-fill", include_str!("../assets/icons/timer-fill.svg")),
    ("timer", include_str!("../assets/icons/timer.svg")),
    ("trash-fill", include_str!("../assets/icons/trash-fill.svg")),
    ("trash", include_str!("../assets/icons/trash.svg")),
    ("warning-circle-fill", include_str!("../assets/icons/warning-circle-fill.svg")),
    ("warning-circle", include_str!("../assets/icons/warning-circle.svg")),
    ("warning-fill", include_str!("../assets/icons/warning-fill.svg")),
    ("warning", include_str!("../assets/icons/warning.svg")),
    ("waves-fill", include_str!("../assets/icons/waves-fill.svg")),
    ("waves", include_str!("../assets/icons/waves.svg")),
    ("wind-fill", include_str!("../assets/icons/wind-fill.svg")),
    ("wind", include_str!("../assets/icons/wind.svg")),
    ("wrench-fill", include_str!("../assets/icons/wrench-fill.svg")),
    ("wrench", include_str!("../assets/icons/wrench.svg")),
    ("x-fill", include_str!("../assets/icons/x-fill.svg")),
    ("x", include_str!("../assets/icons/x.svg")),
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let Some(name) = path.strip_prefix("icons/").and_then(|p| p.strip_suffix(".svg")) else {
            return Ok(None);
        };
        Ok(ICONS.iter().find(|(n, _)| *n == name).map(|(_, doc)| Cow::Borrowed(doc.as_bytes())))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(ICONS.iter().map(|(n, _)| SharedString::from(format!("icons/{n}.svg"))).filter(|p| p.starts_with(path)).collect())
    }
}

/// True when the set has this icon (core supplies icon names for tweaks).
pub fn exists(name: &str) -> bool {
    ICONS.iter().any(|(n, _)| *n == name)
}

/// An icon from the set, `size` px square. Unknown names fall back to "sliders".
pub fn icon(name: &str, size: f32, color: impl Into<Hsla>) -> Svg {
    // Core uses a few short names that are not Phosphor file names.
    let name = match name {
        "film" => "film-strip",
        "film-fill" => "film-strip-fill",
        "speaker" => "speaker-high",
        "speaker-fill" => "speaker-high-fill",
        n => n,
    };
    let name = if exists(name) { name } else { "sliders" };
    svg().path(SharedString::from(format!("icons/{name}.svg"))).size(px(size)).flex_none().text_color(color.into())
}

/// The SenseiDE logo, `side` px square. GPUI shrinks rasters without smoothing, so the copy
/// closest to twice the drawn size is used (crisp at 100% to 200% scaling).
pub fn logo(side: f32) -> gpui::Img {
    use std::sync::{Arc, OnceLock};
    static IMGS: [OnceLock<Arc<gpui::Image>>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    const SIZES: [(f32, &[u8]); 3] = [
        (32., include_bytes!("../assets/logo-32.png")),
        (64., include_bytes!("../assets/logo-64.png")),
        (128., include_bytes!("../assets/logo-128.png")),
    ];
    let want = side * 2.;
    let ix = SIZES.iter().position(|(n, _)| *n >= want).unwrap_or(SIZES.len() - 1);
    let img = IMGS[ix].get_or_init(|| Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, SIZES[ix].1.to_vec()))).clone();
    gpui::img(img).size(px(side)).flex_none()
}
