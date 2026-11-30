#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! SenseiDE: makes Age of Empires II: DE run smoother on low-end PCs without touching the
//! simulation. This crate is only the UI; all work is done by `sensei-core`.
//!
//! `--demo` runs the UI on mock data (no game, no changes to the PC). `--light` starts in the
//! light theme, `--page=<name>` on a given page (boost, effects, launch, mods, options,
//! patches, benchmark, history, settings).

mod app;
mod chrome;
mod engine;
mod icons;
mod model;
mod theme;
mod ui;
mod views;

use gpui::{px, size, App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions};

fn main() {
    // Elevated helper mode for admin tweaks: no window, do one action, exit.
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = engine::cli(&args) {
        std::process::exit(code);
    }
    let demo = std::env::args().any(|a| a == "--demo");
    let light = std::env::args().any(|a| a == "--light");
    // `--page=mods` opens on that page (handy for screenshots and UI work).
    let start = std::env::args().find_map(|a| a.strip_prefix("--page=").and_then(model::Page::parse)).unwrap_or(model::Page::Boost);

    Application::new().with_assets(icons::Assets).run(move |cx: &mut App| {
        ui::text_input::bind_keys(cx);
        let (font, mono) = theme::resolve_fonts(cx);
        let t = if light { theme::Theme::light(font, mono) } else { theme::Theme::dark(font, mono) };
        cx.set_global(t);

        let bounds = Bounds::centered(None, size(px(1060.), px(700.)), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions { title: Some("SenseiDE".into()), appears_transparent: true, traffic_light_position: None }),
            window_min_size: Some(size(px(900.), px(600.))),
            app_id: Some("senseide".into()),
            ..Default::default()
        };
        cx.open_window(opts, |window, cx| cx.new(|cx| app::SenseiApp::new(demo, start, window, cx))).expect("open window");
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
