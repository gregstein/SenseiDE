//! The look, in one place. Two skins share one API, so views never ask which one is active:
//!
//! * **Game art**: Age of Empires II: DE's own UI art (panels, red menu buttons, checkboxes,
//!   the gold slider knot, separators, sketches) and its Trajan Pro font. These files are read
//!   at runtime from the user's install (`resources\_common\wpfg`). They are never copied into
//!   the repo or the binary, and SenseiDE never writes into the game folder. The processed
//!   pieces (9-slice crops, a downscaled background) are cached as PNG/JPEG under
//!   `%APPDATA%\SenseiDE\skin\<build>\`, so later starts only read small files.
//! * **Template**: the same layout drawn with vectors (gold borders, scalloped corners, red
//!   gradient buttons, Palatino Linotype). Used until a game folder is linked, with
//!   `--no-game-art`, and per element whenever one art file is missing.
//!
//! Images are uploaded to the GPU once (GPUI caches them by content hash). Nothing animates.

use crate::icons::icon;
use crate::theme::Theme;
use gpui::{
    canvas, div, img, linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba, AnyElement, Background, Div, Hsla, Image,
    ObjectFit, PathBuilder, Pixels, Point, StyledImage,
};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub type Pic = Arc<Image>;

/// Bump when the processing below changes, so old caches are not reused.
const CACHE_VERSION: u32 = 1;
/// Source inset of the DE panel/dialog 9-slices (P1=P2=84,84 in the game's XAML).
const SLICE: u32 = 84;
/// Written last into a cache folder once every piece is in it.
const MARKER: &str = "complete";

/// A 9-slice: corners keep their size, edges and centre stretch.
pub struct Nine {
    pieces: [Pic; 9],
}

/// A 3-slice (buttons, separators): caps keep their aspect ratio, the middle stretches.
pub struct Three {
    l: Pic,
    m: Pic,
    r: Pic,
    /// Cap width / height in the source image.
    cap: f32,
}

/// Every piece of game art the UI uses. Each one is optional: a missing file falls back to
/// the vector template for that element only.
#[derive(Default)]
pub struct GameArt {
    bg: Option<Pic>,
    panel: Option<Nine>,
    dialog: Option<Nine>,
    /// button_large: normal, hover, disabled.
    big: [Option<Three>; 3],
    /// button_large_checked: normal, hover (selected nav item).
    checked: [Option<Three>; 2],
    /// button_small: normal, hover.
    small: [Option<Three>; 2],
    /// checkbox_red: normal, hover, disabled.
    check: [Option<Pic>; 3],
    tick: Option<Pic>,
    /// slider_knot: normal, hover.
    knot: [Option<Pic>; 2],
    fill: Option<Pic>,
    track: Option<Pic>,
    /// Gold line with the shield in the middle.
    sep: Option<Three>,
    /// Grey line without the shield (left and right halves).
    line: Option<(Pic, Pic)>,
    hr: Option<Pic>,
    lock: Option<Pic>,
    sketches: HashMap<&'static str, Pic>,
}

/// The active skin. `Copy` so it can live in the theme; the art is leaked once per load
/// (a relink is rare, and the pieces are small).
#[derive(Clone, Copy)]
pub struct Skin {
    pub art: Option<&'static GameArt>,
    /// Titles, buttons, navigation: Trajan Pro (from the install) or Palatino Linotype.
    pub title: &'static str,
    /// Body text: Times New Roman, like the game's "Body2" style.
    pub body: &'static str,
}

impl Skin {
    pub fn template(cx: &gpui::App) -> Self {
        let names = cx.text_system().all_font_names();
        let has = |n: &str| names.iter().any(|f| f.eq_ignore_ascii_case(n));
        let title = ["Palatino Linotype", "Book Antiqua", "Georgia"].into_iter().find(|n| has(n)).unwrap_or("Georgia");
        let body = ["Times New Roman", "Georgia"].into_iter().find(|n| has(n)).unwrap_or("Georgia");
        Skin { art: None, title, body }
    }

    pub fn game(&self) -> bool {
        self.art.is_some()
    }

    /// Text as the skin sets titles and buttons: Trajan is all capitals by design; the
    /// template uppercases so Palatino reads the same way.
    pub fn caps(&self, s: &str) -> String {
        s.to_uppercase()
    }
}

/// Which page shows which sketch from the game's main menu.
fn sketch_file(page_title: &str) -> Option<&'static str> {
    Some(match page_title {
        "Boost" => "skirmish",
        "Effects" => "campaigns",
        "Launch" => "quickplay",
        "Mods" => "editor",
        "Hotkeys & Options" => "learntoplay",
        "Benchmark" => "multiplayer",
        "Undo history" => "singleplayer",
        "Settings" => "hostgame",
        _ => return None,
    })
}

const SKETCHES: [&str; 9] = ["skirmish", "campaigns", "quickplay", "editor", "learntoplay", "ranked", "multiplayer", "singleplayer", "hostgame"];

// ---------------------------------------------------------------------------------------------
// Loading (background executor only: decodes and resizes images, reads fonts)

/// `<game dir>\resources\_common\wpfg`.
pub fn wpfg(game_dir: &Path) -> PathBuf {
    game_dir.join("resources").join("_common").join("wpfg")
}

/// Font files to register: Trajan Pro (titles) and Book Antiqua.
pub fn load_fonts(game_dir: &Path) -> Vec<Vec<u8>> {
    let dir = wpfg(game_dir).join("fonts");
    ["TrajanPro-Regular.ttf", "TrajanPro-Bold.ttf", "BKANT.TTF"].iter().filter_map(|f| std::fs::read(dir.join(f)).ok()).collect()
}

enum Op {
    Crop(u32, u32, u32, u32),
    /// Downscale to at most this width, keeping the aspect ratio.
    Fit(u32),
}

struct Loader {
    src: PathBuf,
    cache: Option<PathBuf>,
    /// The cache was filled completely by an earlier run (its marker file exists). A run
    /// that was cut short leaves no marker, so the next start rebuilds every piece.
    complete: bool,
    decoded: HashMap<&'static str, Option<image::RgbaImage>>,
}

fn pic(format: gpui::ImageFormat, bytes: Vec<u8>) -> Pic {
    Arc::new(Image::from_bytes(format, bytes))
}

impl Loader {
    fn source(&mut self, rel: &'static str) -> Option<&image::RgbaImage> {
        let src = &self.src;
        self.decoded.entry(rel).or_insert_with(|| image::open(src.join(rel)).ok().map(|i| i.to_rgba8())).as_ref()
    }

    fn cached(&self, name: &str) -> Option<Vec<u8>> {
        if !self.complete {
            return None;
        }
        std::fs::read(self.cache.as_ref()?.join(name)).ok()
    }

    fn store(&self, name: &str, bytes: &[u8]) {
        if let Some(dir) = &self.cache {
            let _ = std::fs::write(dir.join(name), bytes);
        }
    }

    fn piece(&mut self, key: &str, rel: &'static str, op: Op) -> Option<Pic> {
        let name = format!("{key}.png");
        if let Some(bytes) = self.cached(&name) {
            return Some(pic(gpui::ImageFormat::Png, bytes));
        }
        let src = self.source(rel)?;
        let out = match op {
            Op::Crop(x, y, w, h) => {
                if w == 0 || h == 0 || x + w > src.width() || y + h > src.height() {
                    return None;
                }
                image::imageops::crop_imm(src, x, y, w, h).to_image()
            }
            Op::Fit(max_w) if src.width() > max_w => {
                let h = (src.height() as u64 * max_w as u64 / src.width() as u64).max(1) as u32;
                image::imageops::resize(src, max_w, h, image::imageops::FilterType::Lanczos3)
            }
            Op::Fit(_) => src.clone(),
        };
        let mut bytes = Vec::new();
        out.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png).ok()?;
        self.store(&name, &bytes);
        Some(pic(gpui::ImageFormat::Png, bytes))
    }

    /// The painted main-menu town, downscaled to at most 2560 px wide and darkened by 55% so
    /// text reads on it. Stored as JPEG (it is a photo-like painting).
    fn background(&mut self) -> Option<Pic> {
        let name = "bg.jpg";
        if let Some(bytes) = self.cached(name) {
            return Some(pic(gpui::ImageFormat::Jpeg, bytes));
        }
        let src = image::open(self.src.join("mainmenu/mainmenu_bg.jpg")).ok()?.to_rgb8();
        let mut img = if src.width() > 2560 {
            let h = (src.height() as u64 * 2560 / src.width() as u64) as u32;
            image::imageops::resize(&src, 2560, h, image::imageops::FilterType::Triangle)
        } else {
            src
        };
        for p in img.pixels_mut() {
            for c in p.0.iter_mut() {
                *c = (*c as f32 * 0.45) as u8;
            }
        }
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 88).encode_image(&img).ok()?;
        self.store(name, &bytes);
        Some(pic(gpui::ImageFormat::Jpeg, bytes))
    }

    fn nine(&mut self, key: &str, rel: &'static str, size: u32) -> Option<Nine> {
        let (c, m) = (SLICE, size - 2 * SLICE);
        let cuts = [(0, 0, c, c), (c, 0, m, c), (c + m, 0, c, c), (0, c, c, m), (c, c, m, m), (c + m, c, c, m), (0, c + m, c, c), (c, c + m, m, c), (c + m, c + m, c, c)];
        let mut out = Vec::with_capacity(9);
        for (i, (x, y, w, h)) in cuts.into_iter().enumerate() {
            out.push(self.piece(&format!("{key}-{i}"), rel, Op::Crop(x, y, w, h))?);
        }
        Some(Nine { pieces: out.try_into().ok()? })
    }

    /// 3-slice with caps `cap` px wide; the middle is cut from [cap, mid_end).
    fn three(&mut self, key: &str, rel: &'static str, w: u32, h: u32, cap: u32) -> Option<Three> {
        Some(Three {
            l: self.piece(&format!("{key}-l"), rel, Op::Crop(0, 0, cap, h))?,
            m: self.piece(&format!("{key}-m"), rel, Op::Crop(cap, 0, w - 2 * cap, h))?,
            r: self.piece(&format!("{key}-r"), rel, Op::Crop(w - cap, 0, cap, h))?,
            cap: cap as f32 / h as f32,
        })
    }
}

impl GameArt {
    /// Loads (or reads from the cache) every piece. Never fails: missing files leave holes
    /// that fall back to the template.
    pub fn load(game_dir: &Path, build: &str) -> GameArt {
        let src = wpfg(game_dir).join("resources");
        let cache = std::env::var_os("APPDATA").map(|a| {
            let safe: String = build.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '_' }).collect();
            PathBuf::from(a).join("SenseiDE").join("skin").join(format!("{safe}-v{CACHE_VERSION}"))
        });
        let cache = cache.filter(|d| std::fs::create_dir_all(d).is_ok());
        let complete = cache.as_ref().is_some_and(|d| d.join(MARKER).is_file());
        let mut l = Loader { src, cache, complete, decoded: HashMap::new() };
        let big = |l: &mut Loader, n: &'static str, key: &str| l.three(key, n, 706, 111, 40);
        let mut art = GameArt {
            bg: l.background(),
            panel: l.nine("panel", "panel/panel00.png", 256),
            dialog: l.nine("dialog", "dialog/dialog_popup_9slice.png", 256),
            ..Default::default()
        };
        art.big = [
            big(&mut l, "button_large/button_large_normal.png", "big-n"),
            big(&mut l, "button_large/button_large_hover.png", "big-h"),
            // The disabled art is 707 px wide.
            l.three("big-d", "button_large/button_large_disabled.png", 707, 111, 40),
        ];
        art.checked = [
            big(&mut l, "button_large/button_large_checked_normal.png", "chk-n"),
            big(&mut l, "button_large/button_large_checked_hover.png", "chk-h"),
        ];
        art.small = [
            l.three("small-n", "button_small/button_small_normal.png", 284, 69, 24),
            l.three("small-h", "button_small/button_small_hover.png", 284, 69, 24),
        ];
        art.check = [
            l.piece("check-n", "checkbox/checkbox_red_normal.png", Op::Fit(66)),
            l.piece("check-h", "checkbox/checkbox_red_hover.png", Op::Fit(66)),
            l.piece("check-d", "checkbox/checkbox_red_disabled.png", Op::Fit(66)),
        ];
        art.tick = l.piece("tick", "checkbox/checkbox_tick_yellowgradient.png", Op::Fit(59));
        art.knot = [l.piece("knot-n", "scroll/slider_knot_normal.png", Op::Fit(60)), l.piece("knot-h", "scroll/slider_knot_hover.png", Op::Fit(60))];
        art.fill = l.piece("fill", "scroll/slider2_fill.png", Op::Fit(150));
        art.track = l.piece("track", "scroll/slider2_panel.png", Op::Fit(766));
        // Separators: 1359x74, line in rows ~34-39, shield in columns 650-705.
        art.sep = (|| {
            Some(Three {
                l: l.piece("sep-l", "seperator/seperator.png", Op::Crop(0, 0, 646, 74))?,
                m: l.piece("sep-m", "seperator/seperator.png", Op::Crop(646, 0, 64, 74))?,
                r: l.piece("sep-r", "seperator/seperator.png", Op::Crop(710, 0, 649, 74))?,
                cap: 64. / 74.,
            })
        })();
        art.line = (|| {
            Some((
                l.piece("line-l", "seperator/seperator_grey.png", Op::Crop(0, 33, 640, 8))?,
                l.piece("line-r", "seperator/seperator_grey.png", Op::Crop(719, 33, 640, 8))?,
            ))
        })();
        art.hr = l.piece("hr", "mainmenu/mainmenu_hr.png", Op::Fit(541));
        art.lock = l.piece("lock", "Icons/lock_small_gold.png", Op::Fit(62));
        for s in SKETCHES {
            let rel: &'static str = Box::leak(format!("simplemainmenu/button_image_{s}.png").into_boxed_str());
            if let Some(p) = l.piece(&format!("sketch-{s}"), rel, Op::Fit(420)) {
                art.sketches.insert(s, p);
            }
        }
        if !l.complete {
            if let Some(d) = &l.cache {
                let _ = std::fs::write(d.join(MARKER), b"ok");
            }
        }
        art
    }

    /// True when enough art loaded to call this the game skin (the background and panel).
    pub fn usable(&self) -> bool {
        self.bg.is_some() && self.panel.is_some()
    }
}

// ---------------------------------------------------------------------------------------------
// Template colours

pub fn gold() -> Hsla {
    rgb(0xC9A13B).into()
}
fn ground() -> Hsla {
    rgb(0x15120E).into()
}
fn grad(top: u32, bottom: u32) -> Background {
    linear_gradient(180., linear_color_stop(rgb(top), 0.), linear_color_stop(rgb(bottom), 1.))
}

fn fill(p: &Pic) -> gpui::Img {
    img(p.clone()).object_fit(ObjectFit::Fill)
}

fn layer() -> Div {
    div().absolute().inset_0()
}

// ---------------------------------------------------------------------------------------------
// Drawing

/// The whole-window ground: the painted town (already darkened) or the template brown.
pub fn backdrop(t: &Theme) -> AnyElement {
    match t.skin.art.and_then(|a| a.bg.as_ref()) {
        Some(bg) => layer().bg(ground()).child(img(bg.clone()).size_full().object_fit(ObjectFit::Cover)).into_any_element(),
        None => layer().bg(ground()).into_any_element(),
    }
}

fn nine_layer(n: &Nine, corner: f32) -> Div {
    let p = &n.pieces;
    let c = px(corner);
    let row = |a: &Pic, b: &Pic, d: &Pic, tall: bool| {
        div()
            .flex()
            .flex_row()
            .when(tall, |r| r.flex_1().min_h(px(0.)))
            .when(!tall, |r| r.flex_none().h(c))
            .child(fill(a).flex_none().w(c).h_full())
            .child(fill(b).flex_1().h_full())
            .child(fill(d).flex_none().w(c).h_full())
    };
    layer().flex().flex_col().child(row(&p[0], &p[1], &p[2], false)).child(row(&p[3], &p[4], &p[5], true)).child(row(&p[6], &p[7], &p[8], false))
}

/// Gold scalloped corners for the template panels: two quarter-circle arcs per corner with a
/// ground-coloured band between them, as in the game's panel art.
fn scallops(corner: f32, edge: f32, band: Hsla, line: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (r1, r2) = (corner * 0.58, corner * 0.80);
            let o = b.origin;
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let corners = [(0., 0., 1., 1.), (w, 0., -1., 1.), (0., h, 1., -1.), (w, h, -1., -1.)];
            for (x0, y0, sx, sy) in corners {
                let ring = |ri: f32, ro: f32| -> Vec<Point<Pixels>> {
                    let n = 16;
                    let at = |r: f32, k: usize| {
                        let a = std::f32::consts::FRAC_PI_2 * k as f32 / n as f32;
                        point(o.x + px(x0 + sx * r * a.cos()), o.y + px(y0 + sy * r * a.sin()))
                    };
                    let mut pts: Vec<_> = (0..=n).map(|k| at(ro, k)).collect();
                    pts.extend((0..=n).rev().map(|k| at(ri, k)));
                    pts
                };
                for (ri, ro, color) in [(r1, r2, band), (r1, r1 + edge, line), (r2 - edge, r2, line)] {
                    let mut pb = PathBuilder::fill();
                    pb.add_polygon(&ring(ri, ro), true);
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, color);
                    }
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

/// Background layer for the big content panel (panel00 at half size, or the template).
pub fn panel_layer(t: &Theme, corner: f32) -> AnyElement {
    match t.skin.art.and_then(|a| a.panel.as_ref()) {
        // The art's fill is only 45% black; a little extra keeps body text crisp on the
        // painting. Inset so the transparent scallop bands stay see-through.
        Some(n) => layer()
            .child(div().absolute().top(px(corner * 0.45)).bottom(px(corner * 0.45)).left(px(corner * 0.45)).right(px(corner * 0.45)).bg(gpui::black().opacity(0.30)))
            .child(nine_layer(n, corner))
            .into_any_element(),
        None => layer()
            .bg(rgba(0x161412F0))
            .border_2()
            .border_color(gold())
            .child(scallops(corner, 2., ground(), gold()))
            .into_any_element(),
    }
}

/// Background layer for dialogs and toasts (the thicker dialog frame).
pub fn dialog_layer(t: &Theme, corner: f32) -> AnyElement {
    match t.skin.art.and_then(|a| a.dialog.as_ref()) {
        Some(n) => nine_layer(n, corner).into_any_element(),
        None => layer()
            .bg(rgba(0x0E0C0AF5))
            .border_3()
            .border_color(gold())
            .child(scallops(corner, 3., rgb(0x0E0C0A).into(), gold()))
            .into_any_element(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// Red menu button (button_large).
    Primary,
    /// Smaller red button (button_small), shown in greys.
    Secondary,
    /// Smaller red button in its own colour (destructive actions).
    Danger,
    /// Gold "checked" art: the selected navigation item.
    Checked,
}

fn three_layer(s: &Three, h: f32, gray: bool) -> Div {
    let cap = px((s.cap * h).round());
    layer()
        .flex()
        .flex_row()
        .child(fill(&s.l).grayscale(gray).flex_none().w(cap).h_full())
        .child(fill(&s.m).grayscale(gray).flex_1().h_full())
        .child(fill(&s.r).grayscale(gray).flex_none().w(cap).h_full())
}

/// Background layers of a button `h` px tall: the normal face plus a hover face that shows
/// when the enclosing element with `.group(group)` is hovered.
pub fn button_layers(t: &Theme, face: Face, h: f32, disabled: bool, group: &'static str) -> Vec<AnyElement> {
    let art = t.skin.art;
    let gray = face == Face::Secondary;
    let pair = art.and_then(|a| match face {
        Face::Primary => Some((if disabled { a.big[2].as_ref() } else { a.big[0].as_ref() }, a.big[1].as_ref())),
        Face::Checked => Some((a.checked[0].as_ref(), a.checked[1].as_ref())),
        Face::Secondary | Face::Danger => Some((a.small[0].as_ref(), a.small[1].as_ref())),
    });
    if let Some((Some(normal), hover)) = pair {
        let mut out = vec![three_layer(normal, h, gray).into_any_element()];
        if let (Some(hv), false) = (hover, disabled) {
            out.push(three_layer(hv, h, gray).opacity(0.).group_hover(group, |s| s.opacity(1.)).into_any_element());
        }
        if disabled && face != Face::Primary {
            out.push(layer().bg(gpui::black().opacity(0.2)).into_any_element());
        }
        return out;
    }
    // Template: vertical gradients with a 1px dark edge.
    let (n, hv, edge) = match (face, disabled) {
        (_, true) if face != Face::Checked => ((0x3A3631, 0x2A2723), (0x3A3631, 0x2A2723), 0x1A1714),
        (Face::Primary | Face::Danger, _) => ((0x5E0B0B, 0x8F1212), (0x7A1010, 0xB01818), 0x2A0505),
        (Face::Secondary, _) => ((0x3B3631, 0x26221E), (0x4C463F, 0x332E29), 0x14110E),
        (Face::Checked, _) => ((0xE0A526, 0xA8740E), (0xF2B935, 0xBD8414), 0x4A3204),
    };
    let mut out = vec![layer().bg(grad(n.0, n.1)).border_1().border_color(rgb(edge)).into_any_element()];
    if !disabled {
        out.push(layer().bg(grad(hv.0, hv.1)).border_1().border_color(rgb(edge)).opacity(0.).group_hover(group, |s| s.opacity(1.)).into_any_element());
    }
    out
}

/// The DE checkbox: red square, gold tick. `size` px square. The caller adds id and click
/// handling and sets `.group("chk")` on itself for the hover face.
pub fn checkbox_face(t: &Theme, checked: bool, disabled: bool, size: f32) -> Div {
    let base = div().relative().flex_none().size(px(size));
    if let Some(a) = t.skin.art {
        if let (Some(n), Some(tick)) = (a.check[0].as_ref(), a.tick.as_ref()) {
            let face = if disabled { a.check[2].as_ref().unwrap_or(n) } else { n };
            // A thin gold rim: the game's plain red square is hard to see on the painted backdrop.
            return base
                .border_1()
                .border_color(if disabled { gold().opacity(0.3) } else { gold().opacity(0.75) })
                .child(fill(face).absolute().inset_0().size_full())
                .when_some(a.check[1].as_ref().filter(|_| !disabled), |d, h| {
                    d.child(fill(h).absolute().inset_0().size_full().opacity(0.).group_hover("chk", |s| s.opacity(1.)))
                })
                .when(checked, |d| {
                    // The tick art overhangs the box a little, as in the game.
                    d.child(fill(tick).absolute().left(px(size * 0.06)).top(px(-size * 0.10)).size(px(size)))
                });
        }
    }
    let g = gold();
    base.bg(grad(0x5A0909, 0x7E1010))
        .border_1()
        .border_color(if disabled { g.opacity(0.4) } else { g })
        .flex()
        .items_center()
        .justify_center()
        .when(!disabled, |d| d.group_hover("chk", |s| s.bg(grad(0x741010, 0xA01616))))
        .when(checked, |d| d.child(icon("check-fill", size * 0.72, rgb(0xFFCF40))))
}

/// A gold diamond (slider knot in the template, separator ornament).
pub fn diamond(size: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let c = b.center();
            let r = px(size / 2.);
            let mut pb = PathBuilder::fill();
            pb.add_polygon(&[point(c.x, c.y - r), point(c.x + r, c.y), point(c.x, c.y + r), point(c.x - r, c.y)], true);
            if let Ok(p) = pb.build() {
                window.paint_path(p, color);
            }
        },
    )
    .flex_none()
    .size(px(size))
}

/// Slider track `w` x `h` with the red fill up to `frac` (0..1).
pub fn slider_track(t: &Theme, w: f32, h: f32, frac: f32, disabled: bool) -> Div {
    let fill_w = (w - 4.) * frac;
    if let Some((track, red)) = t.skin.art.and_then(|a| Some((a.track.as_ref()?, a.fill.as_ref()?))) {
        return div()
            .relative()
            .w(px(w))
            .h(px(h))
            .child(fill(track).absolute().inset_0().size_full())
            .child(fill(red).absolute().left(px(2.)).top(px(2.)).h(px(h - 4.)).w(px(fill_w)).when(disabled, |d| d.grayscale(true)));
    }
    div()
        .relative()
        .w(px(w))
        .h(px(h))
        .bg(rgb(0x0E0C0A))
        .border_1()
        .border_color(gold().opacity(0.55))
        .child(
            div()
                .absolute()
                .left(px(1.))
                .top(px(1.))
                .bottom(px(1.))
                .w(px(fill_w))
                .bg(if disabled { grad(0x4A4642, 0x35322E) } else { grad(0x9A1414, 0x5E0B0B) }),
        )
}

/// The gold slider knot, `size` px. Hover face shows on `.group("knob")`.
pub fn knob(t: &Theme, size: f32, disabled: bool) -> AnyElement {
    if let Some(n) = t.skin.art.and_then(|a| a.knot[0].as_ref()) {
        let hover = t.skin.art.and_then(|a| a.knot[1].as_ref());
        return div()
            .relative()
            .size(px(size))
            .child(fill(n).absolute().inset_0().size_full().when(disabled, |d| d.grayscale(true)))
            .when_some(hover.filter(|_| !disabled), |d, h| d.child(fill(h).absolute().inset_0().size_full().opacity(0.).group_hover("knob", |s| s.opacity(1.))))
            .into_any_element();
    }
    let c: Hsla = if disabled { rgb(0x8A8070).into() } else { rgb(0xF0B429).into() };
    div().size(px(size)).flex().items_center().justify_center().child(diamond(size * 0.8, c)).into_any_element()
}

/// Section rule: the gold line with the shield (art) or a gold line with a diamond.
pub fn rule(t: &Theme) -> AnyElement {
    let h = 22.;
    if let Some(s) = t.skin.art.and_then(|a| a.sep.as_ref()) {
        return div()
            .flex()
            .flex_row()
            .h(px(h))
            .child(fill(&s.l).flex_1().h_full())
            .child(fill(&s.m).flex_none().w(px(s.cap * h)).h_full())
            .child(fill(&s.r).flex_1().h_full())
            .into_any_element();
    }
    let g = gold();
    let fade = |rev: bool| {
        let (a, b) = if rev { (g, g.opacity(0.)) } else { (g.opacity(0.), g) };
        div().flex_1().h(px(1.)).bg(linear_gradient(90., linear_color_stop(a, 0.), linear_color_stop(b, 1.)))
    };
    div().flex().flex_row().items_center().gap(px(6.)).h(px(h)).child(fade(false)).child(diamond(9., g)).child(fade(true)).into_any_element()
}

/// Thin line between list rows (seperator_grey without its shield, or a faint gold line).
pub fn row_line(t: &Theme) -> AnyElement {
    if let Some((l, r)) = t.skin.art.and_then(|a| a.line.as_ref()) {
        return div().flex().flex_row().h(px(3.)).opacity(0.55).child(fill(l).flex_1().h_full()).child(fill(r).flex_1().h_full()).into_any_element();
    }
    let g = gold();
    div()
        .h(px(1.))
        .bg(linear_gradient(90., linear_color_stop(g.opacity(0.05), 0.), linear_color_stop(g.opacity(0.32), 0.5)))
        .into_any_element()
}

/// The crossed-swords ornament under page titles.
pub fn ornament(t: &Theme) -> AnyElement {
    let (w, h) = (220., 220. * 94. / 541.);
    if let Some(p) = t.skin.art.and_then(|a| a.hr.as_ref()) {
        return fill(p).flex_none().w(px(w)).h(px(h)).into_any_element();
    }
    let g = gold();
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .w(px(w))
        .h(px(h))
        .child(div().flex_1().h(px(1.)).bg(linear_gradient(90., linear_color_stop(g.opacity(0.), 0.), linear_color_stop(g, 1.))))
        .child(diamond(7., g))
        .child(diamond(11., g))
        .child(diamond(7., g))
        .child(div().flex_1().h(px(1.)).bg(linear_gradient(90., linear_color_stop(g, 0.), linear_color_stop(g.opacity(0.), 1.))))
        .into_any_element()
}

/// The framed main-menu sketch for a page header (game art only).
pub fn sketch(t: &Theme, page_title: &str) -> Option<AnyElement> {
    let p = t.skin.art?.sketches.get(sketch_file(page_title)?)?;
    Some(
        div()
            .flex_none()
            .w(px(152.))
            .h(px(92.))
            .p(px(3.))
            .bg(rgb(0x1A1209))
            .border_1()
            .border_color(rgb(0xFFAE00))
            .child(div().size_full().overflow_hidden().child(img(p.clone()).size_full().object_fit(ObjectFit::Cover)))
            .into_any_element(),
    )
}

/// Small gold lock (needs administrator rights).
pub fn lock(t: &Theme, size: f32) -> AnyElement {
    match t.skin.art.and_then(|a| a.lock.as_ref()) {
        Some(p) => fill(p).flex_none().w(px(size * 62. / 87.)).h(px(size)).into_any_element(),
        None => icon("shield", size, gold()).into_any_element(),
    }
}
