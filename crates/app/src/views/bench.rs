//! Benchmark: runs the game's performance tracker on a replay, shows results and a
//! before/after comparison (sensei_core::bench).

use crate::app::SenseiApp;
use crate::icons::icon;
use crate::model::BenchResult;
use crate::theme::{Theme, RADIUS, T_BODY, T_HEAD, T_SMALL};
use crate::ui::{self, Btn, Kind, Tone};
use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, SharedString};
use std::time::Duration;

const COLS: [(&str, f32); 4] = [("Avg frame", 96.), ("1% low", 88.), ("CPU", 72.), ("", 136.)];

impl SenseiApp {
    fn run_bench(&mut self, cx: &mut Context<Self>) {
        if self.model.bench.running {
            return;
        }
        self.model.bench.running = true;
        cx.notify();
        if self.model.demo {
            // Demo: pretend the run takes 3 s, then add a result.
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let _ = this.update(cx, |this, cx| {
                    let b = &mut this.model.bench;
                    b.running = false;
                    b.results.push(BenchResult {
                        label: format!("Run {}", b.results.len() + 1),
                        when: "Just now".into(),
                        build: this.model.game.build.clone().unwrap_or_default(),
                        avg_frame_ms: 10.9,
                        low_1pct_fps: 60.0,
                        cpu_pct: 49.0,
                    });
                    this.show_toast(Tone::Good, "Benchmark finished.", cx);
                });
            })
            .detach();
        }
    }

    pub fn render_bench(&mut self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let b = &self.model.bench;
        let running = b.running;
        let replay = b.replay.clone();
        let available = b.available;

        let run_card = ui::card(t).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(16.))
                .child(div().flex_none().size(px(40.)).flex().items_center().justify_center().rounded(px(RADIUS)).bg(t.raised).child(icon("film-strip", 20., t.muted)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(div().text_size(px(T_BODY)).text_color(t.text).truncate().child(if available {
                            replay.clone().unwrap_or_else(|| "No replay chosen".into())
                        } else {
                            "Replay benchmark".into()
                        }))
                        .child(div().text_size(px(T_SMALL)).text_color(t.muted).child(if !available {
                            "Coming soon: SenseiDE will play a replay with the game's own performance tracker and compare runs here."
                        } else if running {
                            "Running. The game plays the replay on its own; leave the PC alone for about 3 minutes."
                        } else {
                            "Plays this replay with the game's built-in performance tracker and reads its frame-time log."
                        })),
                )
                .child(Btn::new("bench-replay", Kind::Secondary).icon("folder-open").label("Choose replay").disabled(running || !available).render(t, |_, _, _| {}))
                .child(
                    Btn::new("bench-run", Kind::Primary)
                        .icon("play-fill")
                        .label(if !available { "Coming soon" } else if running { "Running" } else { "Run benchmark" })
                        .disabled(!available || running || replay.is_none() || self.model.game.dir.is_none())
                        .render(t, cx.listener(|this, _, _, cx| this.run_bench(cx))),
                ),
        );

        let compare = match (b.baseline.and_then(|i| b.results.get(i)), b.results.last()) {
            (Some(before), Some(after)) if b.results.len() > 1 && !std::ptr::eq(before, after) => Some(
                div()
                    .flex()
                    .flex_col()
                    .child(ui::section_label("Before and after", Some(format!("{} vs {}", before.label, after.label).into()), t))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(16.))
                            .child(metric("Average frame time", before.avg_frame_ms, after.avg_frame_ms, "ms", true, t))
                            .child(metric("1% low", before.low_1pct_fps, after.low_1pct_fps, "fps", false, t))
                            .child(metric("CPU use", before.cpu_pct, after.cpu_pct, "%", true, t)),
                    ),
            ),
            _ => None,
        };

        let head = {
            let mut h = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(16.))
                .px(px(16.))
                .h(px(40.))
                .bg(t.raised.opacity(0.5))
                .text_size(px(T_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.muted)
                .child(div().flex_1().child("Run"));
            for (name, w) in COLS {
                h = h.child(div().flex_none().w(px(w)).flex().justify_end().child(name));
            }
            h
        };
        let mut rows: Vec<AnyElement> = vec![head.into_any_element()];
        let baseline = b.baseline;
        for (i, r) in b.results.iter().enumerate().rev() {
            let is_base = baseline == Some(i);
            let last: AnyElement = if is_base {
                ui::pill("Baseline", Tone::Accent, t).into_any_element()
            } else {
                Btn::new(SharedString::from(format!("base-{i}")), Kind::Ghost)
                    .label("Set as baseline")
                    .compact()
                    .render(t, cx.listener(move |this, _, _, cx| {
                        this.model.bench.baseline = Some(i);
                        cx.notify();
                    }))
                    .into_any_element()
            };
            let cell = |text: String, w: f32| div().flex_none().w(px(w)).flex().justify_end().text_size(px(T_BODY)).text_color(t.text).child(text);
            rows.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(16.))
                    .px(px(16.))
                    .min_h(px(56.))
                    .border_t_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .child(div().text_size(px(T_BODY)).text_color(t.text).truncate().child(r.label.clone()))
                            .child(div().text_size(px(T_SMALL)).text_color(t.muted).child(format!("{} · build {}", r.when, r.build))),
                    )
                    .child(cell(format!("{:.1} ms", r.avg_frame_ms), COLS[0].1))
                    .child(cell(format!("{:.0} fps", r.low_1pct_fps), COLS[1].1))
                    .child(cell(format!("{:.0} %", r.cpu_pct), COLS[2].1))
                    .child(div().flex_none().w(px(COLS[3].1)).flex().justify_end().child(last))
                    .into_any_element(),
            );
        }

        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header("Benchmark", "Measure instead of guessing: run the same replay before and after a change.", None, t))
            .child(run_card);
        if let Some(c) = compare {
            page = page.child(c);
        }
        page.child(
            div()
                .flex()
                .flex_col()
                .child(ui::section_label("Results", Some(format!("{} runs", b.results.len()).into()), t))
                .child(if b.results.is_empty() { ui::notice(Tone::Neutral, "No runs yet. Results appear here after the first benchmark.", t) } else { ui::list_card(t, rows) }),
        )
        .into_any_element()
    }
}

/// A before/after tile. `lower_better` decides whether the change is good.
fn metric(name: &'static str, before: f32, after: f32, unit: &'static str, lower_better: bool, t: &Theme) -> Div {
    let delta = if before.abs() > f32::EPSILON { (after - before) / before * 100. } else { 0. };
    let good = if lower_better { delta < 0. } else { delta > 0. };
    let tone = if delta.abs() < 0.5 { Tone::Neutral } else if good { Tone::Good } else { Tone::Bad };
    let fmt = |v: f32| if unit == "ms" { format!("{v:.1}") } else { format!("{v:.0}") };
    ui::card(t)
        .flex_1()
        .gap(px(8.))
        .child(div().text_size(px(T_SMALL)).text_color(t.muted).child(name))
        .child(
            div()
                .flex()
                .flex_row()
                .items_end()
                .gap(px(4.))
                .child(div().text_size(px(T_HEAD)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).text_color(t.text).child(fmt(after)))
                .child(div().pb(px(4.)).text_size(px(T_BODY)).text_color(t.muted).child(unit)),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .child(ui::pill(format!("{}{:.0}%", if delta > 0. { "+" } else { "" }, delta), tone, t))
                .child(div().text_size(px(T_SMALL)).text_color(t.muted).child(format!("was {} {unit}", fmt(before)))),
        )
}
