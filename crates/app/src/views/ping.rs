//! Ping: live round-trip time from this PC to each region AoE2 runs its multiplayer servers
//! in (sensei_core::ping), every 2 s while the page is open, with jitter and loss, and which
//! server to pick in the lobby.

use crate::app::SenseiApp;
use crate::theme::{Theme, T_BODY};
use crate::ui::{self, Btn, Kind, Row, Tone};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Hsla};
use crate::icons::icon;
use sensei_core::ping::{lag_check, verdict, LagInput, Level, REGIONS};

/// Bars in each region's line (one minute).
const SLOTS: usize = 30;

fn ms(v: Option<f32>) -> String {
    v.map(|v| format!("{v:.0} ms")).unwrap_or_else(|| "-".into())
}

fn tone(v: f32) -> Tone {
    match verdict(v) {
        "Great" => Tone::Good,
        "Good" => Tone::Accent,
        "Playable" => Tone::Warn,
        _ => Tone::Bad,
    }
}

impl SenseiApp {
    pub fn render_ping(&mut self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let m = &self.monitor;
        let paused = m.ping_paused;
        // Best region: lowest average over the readings so far.
        let best = m.ping.iter().enumerate().filter_map(|(i, s)| s.avg().map(|a| (i, a))).min_by(|a, b| a.1.total_cmp(&b.1));
        let color = |v: f32| -> Hsla {
            match tone(v) {
                Tone::Good => t.good,
                Tone::Accent => t.accent,
                Tone::Warn => t.sun,
                _ => t.bad,
            }
        };

        let hero_text = match best {
            Some((i, avg)) => {
                let r = &REGIONS[i];
                let s = &m.ping[i];
                let shaky = s.jitter().is_some_and(|j| j > 20.0) || s.loss() > 2.0;
                let advice = if shaky {
                    "Your connection is jumpy (big changes between readings or lost ones). Use a network cable instead of Wi-Fi and pause downloads and streams while you play."
                } else {
                    "When you host a lobby, set Server to this region. When you join one, prefer lobbies on it: other regions add delay for you."
                };
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(28.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_none()
                            .items_baseline()
                            .gap(px(6.))
                            .child(div().font_family(t.title_font).font_weight(FontWeight::SEMIBOLD).text_size(px(48.)).line_height(px(52.)).text_color(color(avg)).child(format!("{avg:.0}")))
                            .child(div().text_size(px(18.)).text_color(t.muted).child("ms")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(4.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(div().text_size(px(18.)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).child(format!("Best server for you: {}", r.name)))
                                    .child(ui::pill(verdict(avg), tone(avg), t)),
                            )
                            .child(div().text_size(px(T_BODY)).line_height(px(20.)).text_color(t.muted).child(advice)),
                    )
            }
            None => div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(4.))
                .child(div().text_size(px(18.)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).child(if paused { "Paused" } else { "Measuring..." }))
                .child(div().text_size(px(T_BODY)).text_color(t.muted).child("The first readings take two seconds. If none arrive, check that you are online.")),
        };
        let hero = ui::card(t).p(px(24.)).child(
            div().flex().flex_row().items_center().gap(px(24.)).child(div().flex_1().min_w(px(0.)).child(hero_text)).child(
                Btn::new("ping-pause", if paused { Kind::Primary } else { Kind::Secondary })
                    .icon(if paused { "play" } else { "stop" })
                    .label(if paused { "Resume" } else { "Pause" })
                    .render(t, cx.listener(|this, _, _, cx| {
                        this.monitor.ping_paused = !this.monitor.ping_paused;
                        cx.notify();
                    })),
            ),
        );

        // "Will I lag?": the best region's ping, stability and loss, the connection, and the PC.
        let lag_input = LagInput {
            region: best.map(|(i, avg)| (REGIONS[i].name, avg, m.ping[i].jitter().unwrap_or(0.0), m.ping[i].loss())),
            link: m.link.clone(),
            cpu: m.sys.cpu,
            ram_free: m.sys.ram_total.saturating_sub(m.sys.ram_used),
            busy_app: m.apps.first().filter(|a| a.cpu >= sensei_core::usage::BUSY_CPU).map(|a| a.name.clone()),
            no_answer: m.ping.iter().all(|s| s.samples.len() >= 2 && s.samples.iter().all(|x| x.is_none())),
            game_running: self.model.game.running,
        };
        let (level, checks) = lag_check(&lag_input);
        let look = |l: Level| match l {
            Level::Good => ("check-circle", t.good),
            Level::Warn => ("warning", t.warn),
            Level::Bad => ("warning-circle", t.bad),
        };
        let (headline, sub) = match level {
            Level::Good => ("You should not lag in game", "Everything that causes lag in AoE2 looks fine right now."),
            Level::Warn => ("Some lag is possible", "One or more things below can make units react late or the game stutter. Each one says what to do."),
            Level::Bad => ("You will likely lag in game", "Fix the red items below before you play online."),
        };
        let mut lag = ui::card(t).p(px(24.)).gap(px(16.)).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(14.))
                .child(icon(look(level).0, 32., look(level).1))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().font_family(t.title_font).font_weight(FontWeight::SEMIBOLD).text_size(px(22.)).line_height(px(28.)).child(headline))
                        .child(div().text_size(px(T_BODY)).line_height(px(20.)).text_color(t.muted).child(sub)),
                ),
        );
        for c in &checks {
            let (ic, col) = look(c.level);
            lag = lag.child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(12.))
                    .child(div().pt(px(2.)).child(icon(ic, 18., col)))
                    .child(div().w(px(120.)).flex_none().text_size(px(T_BODY)).line_height(px(22.)).font_weight(FontWeight::SEMIBOLD).child(c.title))
                    .child(div().flex_1().min_w(px(0.)).text_size(px(T_BODY)).line_height(px(22.)).text_color(t.muted).child(c.detail.clone())),
            );
        }

        let num = |s: String, label: &'static str, hot: bool| {
            div()
                .flex()
                .flex_col()
                .items_end()
                .w(px(56.))
                .child(div().text_size(px(T_BODY)).font_weight(FontWeight::SEMIBOLD).text_color(if hot { t.bad } else { t.text }).child(s))
                .child(div().text_size(px(12.)).text_color(t.faint).child(label))
                .into_any_element()
        };
        let rows: Vec<AnyElement> = REGIONS
            .iter()
            .zip(&m.ping)
            .enumerate()
            .map(|(i, (r, s))| {
                let samples: Vec<Option<f32>> = s.samples.iter().copied().collect();
                let avg = s.avg();
                let line_color = avg.map(color).unwrap_or(t.faint);
                let jitter = s.jitter();
                let loss = s.loss();
                // Scaled per region so its ups and downs show, whatever the distance.
                let top = s.samples.iter().flatten().copied().fold(0.0f32, f32::max) * 1.15;
                let mut row = Row::new(r.name)
                    .summary(if best.is_some_and(|(b, _)| b == i) { format!("{}  ·  best for you", r.place) } else { r.place.to_string() })
                    .meta(
                        386.,
                        vec![
                            div().w(px(120.)).child(ui::spark::spark(&samples, top, SLOTS, 28.0, line_color, t)).into_any_element(),
                            num(ms(s.last()), "Now", false),
                            num(ms(avg), "Average", false),
                            num(jitter.map(|j| format!("{j:.0} ms")).unwrap_or_else(|| "-".into()), "Jitter", jitter.is_some_and(|j| j > 20.0)),
                            num(if s.samples.is_empty() { "-".into() } else { format!("{loss:.0}%") }, "Loss", loss > 2.0),
                        ],
                    )
                    .control(96., match avg {
                        Some(a) => ui::pill(verdict(a), tone(a), t).into_any_element(),
                        None => div().into_any_element(),
                    });
                if best.is_some_and(|(b, _)| b == i) {
                    row = row.icon("check-circle", t);
                } else {
                    row = row.icon("cell-signal", t);
                }
                row.render(t).into_any_element()
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header(
                "Ping",
                "Will you lag in game? Live ping to every region AoE2 runs its multiplayer servers in, your connection and your PC, checked every 2 seconds.",
                None,
                t,
            ))
            .child(lag)
            .child(hero)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(ui::section_label("Regions", Some("Every 2 seconds while this page is open".into()), t))
                    .child(ui::list_card(t, rows)),
            )
            .child(ui::notice(
                Tone::Neutral,
                "Measured to Microsoft's data centre in each region, where the game's servers run, so in-game ping is usually within a few ms of these numbers. Under 80 ms is great, up to 150 ms is good, above 250 ms units react late. Jitter over 20 ms or any loss points at Wi-Fi or a busy connection.",
                t,
            ))
            .into_any_element()
    }
}
