#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! SenseiDE: makes Age of Empires II: DE run smoother on low-end PCs without touching the
//! simulation. This crate is only the UI; all work is done by `sensei-core`.
//!
//! `--demo` runs the UI on mock data (no changes to the PC). `--page=<name>` opens a given page
//! (boost, effects, launch, mods, options, benchmark, history, settings).
//! `--no-game-art` keeps the banner a flat field instead of the game's painting, and
//! `--no-game` behaves as if no install was found (the link dialog).

mod app;
mod chrome;
mod engine;
mod icons;
mod model;
mod monitor;
mod skin;
mod theme;
mod thumbs;
mod ui;
mod views;

use gpui::{px, size, App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions};

fn main() {
    // Elevated helper mode for admin tweaks: no window, do one action, exit.
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = engine::cli(&args) {
        std::process::exit(code);
    }
    let has = |f: &str| std::env::args().any(|a| a == f);
    let flags = app::Flags { demo: has("--demo"), no_art: has("--no-game-art"), no_game: has("--no-game") };
    // `--page=mods` opens on that page (handy for screenshots and UI work).
    let start = std::env::args().find_map(|a| a.strip_prefix("--page=").and_then(model::Page::parse)).unwrap_or(model::Page::Boost);

    Application::new().with_assets(icons::Assets).run(move |cx: &mut App| {
        ui::text_input::bind_keys(cx);
        // The template skin until the game's art is loaded from the install.
        let t = theme::Theme::new(skin::Skin::template(cx), theme::resolve_mono(cx));
        cx.set_global(t);

        let bounds = Bounds::centered(None, size(px(1060.), px(700.)), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions { title: Some("SenseiDE".into()), appears_transparent: true, traffic_light_position: None }),
            window_min_size: Some(size(px(900.), px(600.))),
            app_id: Some("senseide".into()),
            ..Default::default()
        };
        cx.open_window(opts, |window, cx| cx.new(|cx| app::SenseiApp::new(flags, start, window, cx))).expect("open window");
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
