//! Benchmark: records the running game's real frame times for a fixed time, saves each run,
//! and compares the newest run with a chosen "before" run (sensei_core::bench).

use crate::app::SenseiApp;
use crate::theme::{Theme, T_BODY, T_SMALL};
use crate::ui::{self, Btn, Kind, Tone};
use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, SharedString};
use std::time::Duration;

/// Recording lengths offered.
const LENGTHS: [(u32, &str); 3] = [(30, "30 s"), (60, "1 min"), (120, "2 min")];
/// Table columns after the run name: (title, width).
const COLS: [(&str, f32); 5] = [("Average", 86.), ("1% low", 76.), ("CPU", 64.), ("RAM", 76.), ("", 150.)];

/// "2026-11-28T21:14:03+01:00" -> "2026-11-28 21:14".
fn short_when(s: &str) -> String {
    s.get(..16).unwrap_or(s).replace('T', " ")
}

impl SenseiApp {
    fn record_bench(&mut self, cx: &mut Context<Self>) {
        if self.model.bench.recording || self.pending > 0 {
            return;
        }
        let seconds = self.model.bench.seconds;
        let label = format!("Run {}", self.model.bench.runs.len() + 1);
        let tweaks_on: Vec<String> = self.model.tweaks.iter().filter(|r| r.on()).map(|r| r.info.title.to_string()).collect();
        self.model.bench.recording = true;
        cx.notify();
        if self.engine.is_none() {
            // Demo: pretend to record for 3 s, then add a run.
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let _ = this.update(cx, |this, cx| {
                    let b = &mut this.model.bench;
                    b.recording = false;
                    let mut r = sensei_core::bench::summarize(&vec![11.2; 600], seconds as f64);
                    r.label = label;
                    r.cpu_pct = 68.;
                    r.peak_ram_mb = 2210.;
                    r.tweaks_on = tweaks_on;
                    b.runs.push(r);
                    this.show_toast(Tone::Good, "Benchmark saved.", cx);
                });
            })
            .detach();
            return;
        }
        self.live(None, cx, move |e| {
            let r = e.bench_capture(seconds, label, tweaks_on)?;
            Ok(format!("Benchmark saved: {:.0} fps average, {:.0} fps in the slowest 1%.", r.avg_fps, r.low_1pct_fps))
        });
    }

    fn bench_baseline(&mut self, id: String, cx: &mut Context<Self>) {
        self.model.bench.baseline = Some(id.clone());
        cx.notify();
        if self.engine.is_some() {
            self.live(None, cx, move |e| e.bench_set_baseline(&id).map(|_| String::new()));
        }
    }

    fn bench_delete(&mut self, id: String, cx: &mut Context<Self>) {
        let b = &mut self.model.bench;
        b.runs.retain(|r| r.id != id);
        if b.baseline.as_deref() == Some(id.as_str()) {
            b.baseline = b.runs.first().map(|r| r.id.clone());
        }
        cx.notify();
        if self.engine.is_some() {
            self.live(None, cx, move |e| e.bench_delete(&id).map(|_| String::new()));
        }
    }

    pub fn render_bench(&mut self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let b = &self.model.bench;
        let recording = b.recording;
        let busy = self.pending > 0 && !recording;
        let game_running = self.model.game.running;
        let linked = self.model.game.dir.is_some() || self.model.demo;

        // How to run it, then the action.
        let picked = LENGTHS.iter().position(|(s, _)| *s == b.seconds).unwrap_or(1);
        let labels: Vec<&'static str> = LENGTHS.iter().map(|(_, l)| *l).collect();
        let steps = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .text_size(px(T_BODY))
            .line_height(px(20.))
            .text_color(t.text)
            .child("Start a replay of a big game (8 players, late game) or a match against the AI, and set the same speed each time.")
            .child("Press Record, then switch to the game. Recording starts when the game window is in front.")
            .child(div().text_color(t.muted).child(
                "SenseiDE reads each frame the game draws from Windows' graphics event log, so the first run asks for administrator rights. Nothing is injected into the game.",
            ));
        let action = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(16.))
            .child(ui::segmented("bench-len", &labels, picked, t, {
                let view = cx.entity().downgrade();
                move |ix, _, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.model.bench.seconds = LENGTHS[ix].0;
                        cx.notify();
                    });
                }
            }))
            .child(div().flex_1())
            .child(
                Btn::new("bench-run", Kind::Primary)
                    .icon(if recording { "timer" } else { "play-fill" })
                    .label(if recording { "Recording..." } else { "Record" })
                    .disabled(recording || busy || !linked)
                    .render(t, cx.listener(|this, _, _, cx| this.record_bench(cx))),
            );
        let run_card = ui::card(t).p(px(24.)).gap(px(18.)).child(steps).child(action);

        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header("Benchmark", "Measure instead of guessing: record the same replay before and after a change, and compare.", None, t))
            .child(run_card);
        if recording {
            page = page.child(ui::notice(
                Tone::Accent,
                format!(
                    "Recording for {} once the game is in front (SenseiDE waits up to 2 minutes). Keep the replay running; this page updates when it is done.",
                    LENGTHS[picked].1
                ),
                t,
            ));
        } else if !game_running && !self.model.demo {
            page = page.child(ui::notice(Tone::Neutral, "The game is not running. Start it and open a replay first.", t));
        }

        // Before / after.
        if let (Some(before), Some(after)) = (b.baseline_run(), b.runs.last()) {
            if before.id != after.id {
                page = page.child(
                    div()
                        .flex()
                        .flex_col()
                        .child(ui::section_label("Before and after", Some(format!("{} vs {}", before.label, after.label).into()), t))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(px(16.))
                                .child(metric("Average frame rate", before.avg_fps, after.avg_fps, "fps", false, t))
                                .child(metric("Slowest 1% of frames", before.low_1pct_fps, after.low_1pct_fps, "fps", false, t))
                                .child(metric("Game CPU use", before.cpu_pct, after.cpu_pct, "%", true, t)),
                        ),
                );
            }
        }

        // Saved runs.
        let mut head = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(16.))
            .px(px(20.))
            .h(px(40.))
            .bg(t.raised.opacity(0.5))
            .text_size(px(T_SMALL))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(t.muted)
            .child(div().flex_1().child("Run"));
        for (name, w) in COLS {
            head = head.child(div().flex_none().w(px(w)).flex().justify_end().child(name));
        }
        let mut rows: Vec<AnyElement> = vec![head.into_any_element()];
        let baseline = b.baseline.clone();
        for r in b.runs.iter().rev() {
            let is_base = baseline.as_deref() == Some(r.id.as_str());
            let (id1, id2) = (r.id.clone(), r.id.clone());
            let actions = div()
                .flex()
                .flex_row()
                .items_center()
                .justify_end()
                .gap(px(4.))
                .child(if is_base {
                    ui::pill("Before", Tone::Accent, t).into_any_element()
                } else {
                    Btn::new(SharedString::from(format!("base-{}", r.id)), Kind::Ghost)
                        .label("Use as before")
                        .compact()
                        .render(t, cx.listener(move |this, _, _, cx| this.bench_baseline(id1.clone(), cx)))
                        .into_any_element()
                })
                .child(ui::icon_button(SharedString::from(format!("del-{}", r.id)), "trash", "Delete this run", t, cx.listener(move |this, _, _, cx| {
                    this.bench_delete(id2.clone(), cx)
                })));
            let cell = |text: String, w: f32, strong: bool| {
                div()
                    .flex_none()
                    .w(px(w))
                    .flex()
                    .justify_end()
                    .text_size(px(T_BODY))
                    .when(strong, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .text_color(t.text)
                    .child(text)
            };
            let detail = {
                let mut parts = vec![short_when(&r.when), format!("{:.0} s", r.seconds)];
                if !r.tweaks_on.is_empty() {
                    parts.push(format!("{} boosts on", r.tweaks_on.len()));
                }
                parts.join("  ·  ")
            };
            rows.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(16.))
                    .px(px(20.))
                    .min_h(px(60.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(t.text).truncate().child(r.label.clone()))
                            .child(div().text_size(px(T_SMALL)).text_color(t.muted).truncate().child(detail)),
                    )
                    .child(cell(format!("{:.0} fps", r.avg_fps), COLS[0].1, true))
                    .child(cell(format!("{:.0} fps", r.low_1pct_fps), COLS[1].1, false))
                    .child(cell(format!("{:.0} %", r.cpu_pct), COLS[2].1, false))
                    .child(cell(if r.peak_ram_mb > 0. { format!("{:.1} GB", r.peak_ram_mb / 1024.) } else { "-".into() }, COLS[3].1, false))
                    .child(div().flex_none().w(px(COLS[4].1)).child(actions))
                    .into_any_element(),
            );
        }
        page.child(
            div()
                .flex()
                .flex_col()
                .child(ui::section_label("Saved runs", Some(format!("{} runs", b.runs.len()).into()), t))
                .child(if b.runs.is_empty() { ui::notice(Tone::Neutral, "No runs yet. Your first recording appears here.", t) } else { ui::list_card(t, rows) }),
        )
        .into_any_element()
    }
}

/// A before/after tile. `lower_better` decides whether the change is good.
fn metric(name: &'static str, before: f64, after: f64, unit: &'static str, lower_better: bool, t: &Theme) -> Div {
    let delta = if before.abs() > f64::EPSILON { (after - before) / before * 100. } else { 0. };
    let good = if lower_better { delta < 0. } else { delta > 0. };
    let tone = if delta.abs() < 0.5 { Tone::Neutral } else if good { Tone::Good } else { Tone::Bad };
    ui::card(t)
        .flex_1()
        .gap(px(8.))
        .child(div().text_size(px(T_SMALL)).text_color(t.muted).child(name))
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap(px(4.))
                .child(div().text_size(px(36.)).line_height(px(40.)).font_family(t.title_font).font_weight(FontWeight::SEMIBOLD).text_color(t.text).child(format!("{after:.0}")))
                .child(div().text_size(px(T_BODY)).text_color(t.muted).child(unit)),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .child(ui::pill(format!("{}{:.0}%", if delta > 0. { "+" } else { "" }, delta), tone, t))
                .child(div().text_size(px(T_SMALL)).text_color(t.muted).child(format!("was {before:.0} {unit}"))),
        )
}
