//! Slowdowns: what is using the PC right now (CPU, memory, disk per app, Windows services by
//! name), what has kept it busy over time, and what to do about each one
//! (sensei_core::usage, live readings in crate::monitor).

use crate::app::SenseiApp;
use crate::model::format_size;
use crate::theme::{Theme, T_BODY, T_SMALL};
use crate::ui::{self, Btn, Kind, Row, Tone};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Hsla, SharedString};
use sensei_core::usage::{self, AppUsage, Kind as AppKind};

/// Rows shown before "Show all".
const TOP: usize = 8;

fn kind_icon(k: AppKind) -> &'static str {
    match k {
        AppKind::Browser => "monitor",
        AppKind::Launcher => "game-controller",
        AppKind::Sync => "arrows-clockwise",
        AppKind::Chat => "speaker-high",
        AppKind::Windows => "gear",
        AppKind::Service => "wrench",
        AppKind::Security => "shield-check",
        AppKind::App => "stack",
    }
}

/// "3 h 12 min", "14 min", "40 s".
pub fn duration(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{} h {} min", s / 3600, (s % 3600) / 60)
    } else if s >= 60 {
        format!("{} min", s / 60)
    } else {
        format!("{s} s")
    }
}

/// "2026-12-01T12:10:03+01:00" -> "1 Dec 12:10".
pub fn short_time(s: &str) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (Some(mo), Some(d), Some(hm)) = (s.get(5..7).and_then(|x| x.parse::<usize>().ok()), s.get(8..10).and_then(|x| x.parse::<u32>().ok()), s.get(11..16)) else {
        return s.to_string();
    };
    format!("{d} {} {hm}", M.get(mo.wrapping_sub(1)).unwrap_or(&""))
}

fn rate(bps: u64) -> String {
    if bps < 64 * 1024 {
        "-".into()
    } else {
        format!("{}/s", format_size(bps))
    }
}

/// Is this reading worth a row at all?
fn noticeable(a: &AppUsage) -> bool {
    a.cpu >= 0.5 || a.ram >= 150 * 1_048_576 || a.io >= 256 * 1024
}

impl SenseiApp {
    fn close_app(&mut self, key: String, name: String, cx: &mut Context<Self>) {
        self.monitor.confirm_close = None;
        if self.model.demo {
            self.monitor.apps.retain(|a| a.key != key);
            self.show_toast(Tone::Good, format!("Closed {name}."), cx);
            return;
        }
        cx.spawn(async move |this, cx| {
            let k = key.clone();
            let r = cx.background_executor().spawn(async move { usage::close(&k) }).await;
            let _ = this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.monitor.apps.retain(|a| a.key != key);
                    this.show_toast(Tone::Good, format!("Closed {name}."), cx);
                }
                Err(e) => this.show_toast(Tone::Bad, format!("{e:#}"), cx),
            });
        })
        .detach();
    }

    pub fn render_slowdowns(&mut self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let m = &self.monitor;
        let gb = |b: u64| format!("{:.1} GB", b as f64 / 1_073_741_824.0);
        let ram_pct = if m.sys.ram_total > 0 { m.sys.ram_used as f32 * 100.0 / m.sys.ram_total as f32 } else { 0.0 };
        let shown: Vec<&AppUsage> = m.apps.iter().filter(|a| m.show_all || noticeable(a)).take(if m.show_all { usize::MAX } else { TOP }).collect();
        let hidden = m.apps.len().saturating_sub(shown.len());

        // The headline: how busy the PC is, and who is responsible.
        let top = m.apps.first().filter(|a| a.cpu >= usage::BUSY_CPU || a.io >= usage::BUSY_IO);
        let (headline, line): (String, String) = if !m.ready {
            ("Measuring...".into(), "The first reading takes two seconds.".into())
        } else if m.sys.cpu >= 70.0 || ram_pct >= 90.0 {
            let who = top.map(|a| format!(" {} is the biggest user.", a.name)).unwrap_or_default();
            ("Your PC is under heavy load".into(), format!("The game will have less room to run.{who} Close what you do not need before you play."))
        } else if let Some(a) = top {
            (format!("{} is keeping your PC busy", a.name), "See below for what to do about it, then check again.".into())
        } else if m.sys.cpu >= 40.0 {
            ("Your PC is fairly busy".into(), "No single app stands out: many small ones add up. Close the ones you do not need before you play.".into())
        } else {
            ("Your PC is calm".into(), "Nothing is using much CPU, memory or disk right now. A good moment to play.".into())
        };
        let cpu_color: Hsla = if m.sys.cpu >= 70.0 { t.bad } else if m.sys.cpu >= 40.0 { t.sun } else { t.accent };
        let hist: Vec<Option<f32>> = m.cpu_hist.iter().map(|v| Some(*v)).collect();
        let stat = |big: String, small: String| {
            div()
                .flex()
                .flex_col()
                .flex_none()
                .w(px(190.))
                .gap(px(2.))
                .child(div().font_family(t.title_font).font_weight(FontWeight::SEMIBOLD).text_size(px(32.)).line_height(px(38.)).child(big))
                .child(div().text_size(px(T_SMALL)).text_color(t.muted).child(small))
        };
        let hero = ui::card(t)
            .p(px(24.))
            .gap(px(18.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(div().text_size(px(18.)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).child(headline))
                    .child(div().text_size(px(T_BODY)).line_height(px(20.)).text_color(t.muted).child(line)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(24.))
                    .child(stat(format!("{:.0}%", m.sys.cpu), "Processor in use".into()))
                    .child(stat(format!("{ram_pct:.0}%"), format!("Memory: {} of {}", gb(m.sys.ram_used), gb(m.sys.ram_total))))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(6.))
                            .child(ui::spark::spark(&hist, 100.0, crate::monitor::CPU_KEEP, 44.0, cpu_color, t))
                            .child(div().text_size(px(T_SMALL)).text_color(t.muted).child("Processor, last two minutes")),
                    ),
            );

        // Right now.
        let mut rows: Vec<AnyElement> = Vec::new();
        for a in &shown {
            let confirming = m.confirm_close.as_deref() == Some(a.key.as_str());
            let (k1, k2, name) = (a.key.clone(), a.key.clone(), a.name.clone());
            let num = |s: String, label: &'static str, hot: bool| {
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .w(px(70.))
                    .child(div().text_size(px(T_BODY)).font_weight(FontWeight::SEMIBOLD).text_color(if hot { t.bad } else { t.text }).child(s))
                    .child(div().text_size(px(12.)).text_color(t.faint).child(label))
                    .into_any_element()
            };
            let control: AnyElement = if !a.closable {
                div().into_any_element()
            } else if confirming {
                Btn::new(SharedString::from(format!("close-yes-{}", a.key)), Kind::Danger)
                    .label("Yes, close")
                    .compact()
                    .render(t, cx.listener(move |this, _, _, cx| this.close_app(k1.clone(), name.clone(), cx)))
                    .into_any_element()
            } else {
                Btn::new(SharedString::from(format!("close-{}", a.key)), Kind::Ghost)
                    .icon("x")
                    .label("Close")
                    .compact()
                    .render(t, cx.listener(move |this, _, _, cx| {
                        this.monitor.confirm_close = Some(k2.clone());
                        cx.notify();
                    }))
                    .into_any_element()
            };
            let procs = if a.processes > 1 { format!("{} processes", a.processes) } else { "1 process".into() };
            let mut row = Row::new(a.name.clone())
                .icon(kind_icon(a.kind), t)
                .title_extra(ui::pill(a.kind.label(), Tone::Neutral, t))
                .title_extra(div().text_size(px(T_SMALL)).text_color(t.faint).child(procs))
                .summary(usage::advice(&a.key).unwrap_or("Close it if you will not need it while you play."))
                .meta(
                    234.,
                    vec![
                        num(format!("{:.0}%", a.cpu), "CPU", a.cpu >= 25.0),
                        num(format_size(a.ram), "Memory", a.ram >= 1_500 * 1_048_576),
                        num(rate(a.io), "Disk", a.io >= usage::BUSY_IO),
                    ],
                )
                .control(110., control);
            if confirming {
                row = row.note(format!("Closes every {} window and process. Anything unsaved in it is lost.", a.name), t.warn);
            }
            rows.push(row.render(t).into_any_element());
        }
        let now_list = if rows.is_empty() { ui::notice(Tone::Neutral, if m.ready { "Nothing noticeable is running." } else { "Measuring..." }, t) } else { ui::list_card(t, rows) };
        let show_all_btn = Btn::new("usage-all", Kind::Ghost)
            .label(if m.show_all { "Show the busiest only".to_string() } else { format!("Show all ({hidden} more)") })
            .compact()
            .disabled(!m.show_all && hidden == 0)
            .render(t, cx.listener(|this, _, _, cx| {
                this.monitor.show_all = !this.monitor.show_all;
                cx.notify();
            }));

        // Over time.
        let tr = &m.tracker;
        let worst = tr.worst(10);
        let mut hist_rows: Vec<AnyElement> = Vec::new();
        for (key, r) in &worst {
            let share = if tr.tracked_secs > 0.0 { r.busy_secs / tr.tracked_secs * 100.0 } else { 0.0 };
            let mut row = Row::new(r.name.clone())
                    .icon(kind_icon(r.kind), t)
                    .title_extra(ui::pill(r.kind.label(), Tone::Neutral, t))
                    .summary(format!(
                        "Busy for {} ({share:.0}% of the tracked time). Average {:.1}% CPU, peak {:.0}% CPU and {} memory. Last busy {}.",
                        duration(r.busy_secs),
                        r.avg_cpu(),
                        r.peak_cpu,
                        format_size(r.peak_ram),
                        short_time(&r.last_busy)
                    ))
                    .meta(
                        110.,
                        vec![div()
                            .text_size(px(T_BODY))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if share >= 10.0 { t.bad } else { t.text })
                            .child(duration(r.busy_secs))
                            .into_any_element()],
                    );
            if let Some(tip) = usage::advice(key) {
                row = row.note(tip, t.muted);
            }
            hist_rows.push(row.render(t).into_any_element());
        }
        let since = if tr.since.is_empty() { String::new() } else { format!("Since {}  ·  {} tracked", short_time(&tr.since), duration(tr.tracked_secs)) };
        let over_time = if hist_rows.is_empty() {
            ui::notice(Tone::Neutral, "Nothing has kept your PC busy yet. Apps that use more than 10% of the processor or 5 MB/s of disk show up here.", t)
        } else {
            ui::list_card(t, hist_rows)
        };
        let reset = Btn::new("usage-reset", Kind::Ghost).icon("arrow-counter-clockwise").label("Start over").compact().disabled(worst.is_empty()).render(
            t,
            cx.listener(|this, _, _, cx| {
                this.monitor.tracker.reset();
                this.save_tracker();
                this.show_toast(Tone::Good, "Tracking starts over from now.", cx);
            }),
        );

        let section = |label: &'static str, aside: Option<SharedString>, action: AnyElement, body: gpui::Div| {
            div()
                .flex()
                .flex_col()
                .child(div().flex().flex_row().items_end().gap(px(16.)).child(div().flex_1().min_w(px(0.)).child(ui::section_label(label, aside, t))).child(div().pb(px(6.)).child(action)))
                .child(body)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header(
                "Slowdowns",
                "What is using your PC right now, and what keeps slowing it down over time, with what to do about each one. Check it before a ranked game.",
                None,
                t,
            ))
            .child(hero)
            .child(section("Right now", Some("Updates every 2 seconds".into()), show_all_btn.into_any_element(), now_list))
            .child(section("Over time", (!since.is_empty()).then(|| SharedString::from(since)), reset.into_any_element(), over_time))
            .child(ui::notice(
                Tone::Neutral,
                "Tracking runs while SenseiDE is open (a quick reading every 10 seconds in the background). Windows parts, security, Steam and the game cannot be closed from here.",
                t,
            ))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(duration(40.0), "40 s");
        assert_eq!(duration(14.0 * 60.0), "14 min");
        assert_eq!(duration(3.0 * 3600.0 + 12.0 * 60.0), "3 h 12 min");
        assert_eq!(short_time("2026-12-01T12:10:03+01:00"), "1 Dec 12:10");
    }
}
