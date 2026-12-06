//! Boost: the low-end preset, the savings estimate and every tweak, biggest impact first.

use crate::app::SenseiApp;
use crate::icons::icon;
use crate::model::TweakRow;
use sensei_core::savings::{self, Saving};
use sensei_core::Category;
use crate::theme::{Theme, T_BODY};
use crate::ui::{self, Btn, Kind, Row, Slider, Tone};
use crate::ui::tooltip::tip;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Window};
use sensei_core::TweakState;

/// Width of the control column (slider + readout), shared by every row for alignment.
const CONTROL_W: f32 = 204.;

/// The saving next to a tweak's title, kept to one quiet figure (the biggest part); the full
/// breakdown is in its tooltip. Sliders show what their current (or dragged) value saves,
/// switches what turning them on saves. Green once it is on.
fn saving_tag(row: &TweakRow, t: &Theme) -> Option<AnyElement> {
    let slider = row.info.range.is_some();
    let x = if slider { saving_now(row) } else { savings::estimate(row.info.id, None) };
    let parts = saving_parts(&x);
    let first = parts.first()?.clone();
    let active = slider || row.on();
    let color = if !active { t.faint } else if x.cpu < -0.005 { t.warn } else { t.good };
    let how = if x.measured { "Measured on a real PC" } else { "Estimate" };
    let lead = if x.cpu < -0.005 || x.gpu < -0.005 {
        "Compared with the game's defaults, the game uses"
    } else if slider || row.on() {
        "Compared with the game's defaults, this saves"
    } else {
        "Turning it on saves (compared with the game's defaults)"
    };
    Some(
        div()
            .id(SharedString::from(format!("saving-{}", row.info.id)))
            .flex_none()
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .child(if x.measured { first } else { format!("~{first}") })
            .tooltip(tip(format!("{lead}: {}. {how}.", parts.join(", "))))
            .into_any_element(),
    )
}

/// Slider readout. TweakInfo has no unit field, so units are known by id here.
fn readout(id: &str, v: i64) -> String {
    if id == sensei_core::tweaks::ids::FPS_CAP {
        if v >= 301 { "No cap".into() } else { format!("{v} fps") }
    } else if id.contains("scale") {
        format!("{v} %")
    } else {
        v.to_string()
    }
}

/// Boost sections, biggest gains first.
const IMPACT_GROUPS: [(&str, &str, &str); 3] = [
    ("High", "High impact", "The biggest gains, start here"),
    ("Medium", "Medium impact", "Worth it on low-end PCs"),
    ("Low", "Low impact", "Small gains that add up"),
];

fn category_label(c: Category) -> &'static str {
    match c {
        Category::Graphics => "Graphics",
        Category::System => "Windows",
        Category::Assets => "Game files",
        _ => "",
    }
}

fn category_rank(c: Category) -> u8 {
    match c {
        Category::Graphics => 0,
        Category::System => 1,
        _ => 2,
    }
}

/// What this tweak saves as it is set now (sliders at their current or dragged value).
fn saving_now(r: &TweakRow) -> Saving {
    match r.info.range {
        Some(_) => savings::estimate(r.info.id, Some(r.value())),
        None if r.on() => savings::estimate(r.info.id, None),
        None => Saving::default(),
    }
}

fn weight(x: &Saving) -> f32 {
    x.cpu + x.gpu + x.ram_mb / 2000.0
}

/// What it would save once turned on (sliders: the better of now and the recommended value).
/// Tweaks that cannot be used on this PC keep what they save now.
fn saving_on(r: &TweakRow) -> Saving {
    if r.unavailable().is_some() || r.info.needs_admin && !r.on() {
        return saving_now(r);
    }
    match r.info.range {
        Some((_, _, _, rec)) => {
            let now = saving_now(r);
            let at_rec = savings::estimate(r.info.id, Some(rec));
            if weight(&at_rec) > weight(&now) { at_rec } else { now }
        }
        None => savings::estimate(r.info.id, None),
    }
}

/// "-18%" saved, "+40%" more, or "2.6× more" when it is at least double.
fn pct(x: f32) -> String {
    let p = (x * 100.0).round() as i32;
    if p <= -100 {
        format!("{:.1}× more", 1.0 - x)
    } else if p > 0 {
        format!("-{p}%")
    } else if p < 0 {
        format!("+{}%", -p)
    } else {
        "0%".into()
    }
}

fn mem(mb: f32) -> String {
    if mb >= 1000.0 {
        format!("-{:.1} GB", mb / 1024.0)
    } else if mb >= 1.0 {
        format!("-{mb:.0} MB")
    } else {
        "0 MB".into()
    }
}

/// "-18% GPU", "-2.0 GB RAM": the one or two biggest parts of a saving.
fn saving_parts(x: &Saving) -> Vec<String> {
    if x.is_zero() {
        return Vec::new();
    }
    let mut parts: Vec<(f32, String)> = Vec::new();
    if x.cpu.abs() >= 0.005 {
        parts.push((x.cpu.abs(), format!("{} CPU", pct(x.cpu))));
    }
    if x.gpu.abs() >= 0.005 {
        parts.push((x.gpu.abs(), format!("{} GPU", pct(x.gpu))));
    }
    if x.ram_mb >= 1.0 {
        parts.push((x.ram_mb / 2000.0, format!("{} RAM", mem(x.ram_mb))));
    }
    parts.sort_by(|a, b| b.0.total_cmp(&a.0));
    parts.into_iter().map(|p| p.1).collect()
}

impl SenseiApp {
    pub fn render_boost(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let preset_total = self.model.preset.len();
        let preset_done = self
            .model
            .preset
            .iter()
            .filter(|(id, v)| {
                self.model.tweak(id).is_some_and(|r| match (v, &r.state) {
                    (Some(v), TweakState::Value(x)) => x == v,
                    (None, s) => matches!(s, TweakState::On),
                    _ => false,
                })
            })
            .count();
        let any_undo = !self.model.history.is_empty();
        // "Apply all": every tweak that needs no administrator rights.
        let all_left = self.model.tweaks.iter().filter(|r| !r.info.needs_admin && !r.on() && !r.preexisting() && !sensei_core::tweaks::NOT_IN_APPLY_ALL.contains(&r.info.id) && self.tweak_lock(r.info.id).is_none()).count();
        let admin_left = self.admin_tweaks_left();
        let apply_all = Btn::new("apply-all", Kind::Secondary)
            .icon("lightning")
            .label(if all_left == 0 { "All applied".to_string() } else { format!("Apply all ({all_left})") })
            .disabled(all_left == 0 || self.pending > 0)
            .render(t, cx.listener(|this, _, _, cx| this.apply_all(cx)));

        // The preset is the one thing most people come for: a large count of what is on,
        // a bar of the same, and the two actions.
        let frac = if preset_total > 0 { preset_done as f32 / preset_total as f32 } else { 0. };
        let complete = preset_done == preset_total && preset_total > 0;
        let preset = ui::card(t).p(px(24.)).gap(px(18.)).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(28.))
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .gap(px(6.))
                        .child(
                            div()
                                .font_family(t.title_font).font_weight(gpui::FontWeight::SEMIBOLD)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(48.))
                                .line_height(px(52.))
                                .text_color(if complete { t.accent } else { t.text })
                                .child(preset_done.to_string()),
                        )
                        .child(div().text_size(px(18.)).text_color(t.muted).child(format!("of {preset_total}"))),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(4.))
                        .child(div().text_size(px(18.)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).child("Low-end preset"))
                        .child(div().text_size(px(T_BODY)).line_height(px(20.)).text_color(t.muted).child(
                            "The tweaks that help most in 8-player games on low-end PCs. All are online-safe, and your current values are saved first.",
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_none()
                        .gap(px(8.))
                        .child(Btn::new("undo-all", Kind::Secondary).label("Undo all").disabled(!any_undo).render(t, cx.listener(|this, _, _, cx| this.undo_all(cx))))
                        .child(
                            Btn::new("apply-preset", Kind::Primary)
                                .label(if complete { "Applied" } else { "Apply recommended" })
                                .disabled(preset_total == 0 || complete)
                                .render(t, cx.listener(|this, _, _, cx| this.apply_preset(cx))),
                        ),
                ),
        )
        .child(
            div()
                .relative()
                .h(px(6.))
                .rounded(px(3.))
                .bg(t.text.opacity(0.08))
                .child(div().absolute().left_0().top_0().h_full().w(gpui::relative(frac)).rounded(px(3.)).bg(t.accent)),
        );

        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header(
                "Boost",
                "Lighter settings for smoother games. Each tweak says when to turn it on. All are safe for online play and each one can be undone on its own.",
                Some(apply_all.into_any_element()),
                t,
            ))
            .child(preset)
            .child(self.render_estimator(t, cx));
        if all_left == 0 && admin_left > 0 {
            page = page.child(ui::notice(
                Tone::Neutral,
                format!("Everything else is on. {admin_left} more need administrator rights, so they are left for you to turn on one by one below (Windows asks each time)."),
                t,
            ));
        }

        if self.model.game.stuck.is_some() {
            page = page.child(ui::notice(Tone::Warn, "The game was closed but is stuck in memory, so its settings stay locked. Press End it in the banner to free them.", t));
        } else if self.model.game.running {
            page = page.child(ui::notice(Tone::Warn, "The game is running. Graphics settings and game files can be changed once it closes; Windows tweaks work now.", t));
        }

        if self.model.tweaks.is_empty() {
            page = page.child(ui::notice(Tone::Neutral, "No tweaks available yet.", t));
        }

        for (impact, label, blurb) in IMPACT_GROUPS {
            let mut ids: Vec<usize> =
                self.model.tweaks.iter().enumerate().filter(|(_, r)| r.info.impact.eq_ignore_ascii_case(impact)).map(|(i, _)| i).collect();
            if ids.is_empty() {
                continue;
            }
            // Graphics first, then Windows, then game files; catalogue order inside each.
            ids.sort_by_key(|i| (category_rank(self.model.tweaks[*i].info.category), *i));
            let on = ids.iter().filter(|i| self.model.tweaks[**i].on()).count();
            let mut rows = Vec::with_capacity(ids.len());
            for (n, i) in ids.into_iter().enumerate() {
                let row = self.model.tweaks[i].clone();
                rows.push(self.tweak_row(&row, n == 0, t, window, cx));
            }
            page = page.child(
                div()
                    .flex()
                    .flex_col()
                    .child(ui::section_label(label, Some(SharedString::from(format!("{blurb}  \u{b7}  {on} of {} on", rows.len()))), t))
                    .child(ui::list_card(t, rows)),
            );
        }
        page.into_any_element()
    }

    /// "Estimated savings": what the tweaks that are on save now, and what turning on the rest
    /// would. Click the header to fold it to one line (remembered in settings).
    fn render_estimator(&self, t: &Theme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let rows = &self.model.tweaks;
        let now = savings::combine(rows.iter().map(saving_now));
        let all = savings::combine(rows.iter().map(saving_on));
        let folded = self.savings_collapsed;
        // "up to" only when turning on the rest would change the figure as shown.
        let more = |a: f32, b: f32, f: &dyn Fn(f32) -> String, tol: f32| (b - a >= tol && f(a) != f(b)).then(|| format!("up to {}", f(b)));
        let stats = [
            ("cpu", "Processor (CPU)", pct(now.cpu), more(now.cpu, all.cpu, &pct, 0.005), now.cpu < -0.005),
            ("monitor", "Graphics card (GPU)", pct(now.gpu), more(now.gpu, all.gpu, &pct, 0.005), now.gpu < -0.005),
            ("stack", "Memory (RAM)", mem(now.ram_mb), more(now.ram_mb, all.ram_mb, &mem, 1.0), false),
        ];
        let caret = icon("caret-down", 14., t.muted)
            .with_transformation(gpui::Transformation::rotate(gpui::radians(if folded { -std::f32::consts::FRAC_PI_2 } else { 0. })));
        let mut head = div()
            .id("savings-head")
            .flex()
            .flex_row()
            .items_center()
            .cursor_pointer()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .flex_none()
                    .child(caret)
                    .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("Estimated savings"))
                    .child(
                        div()
                            .id("savings-info")
                            .child(icon("info", 15., t.faint))
                            .tooltip(tip("Versus the game's defaults, with the tweaks you have on now. Graphics figures are measured; the rest are estimates and vary by PC, map and players.")),
                    ),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.savings_collapsed = !this.savings_collapsed;
                if let Some(e) = &this.engine {
                    let _ = e.set_savings_collapsed(this.savings_collapsed);
                }
                cx.notify();
            }));
        if folded {
            // One line: the three figures, small, on the right of the header.
            let mut inline = div().flex().flex_row().items_center().gap(px(18.)).ml_auto();
            for (ic, _, big, _, bad) in &stats {
                inline = inline.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.))
                        .child(icon(ic, 15., t.muted))
                        .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(if *bad { t.warn } else { t.text }).child(big.clone())),
                );
            }
            return ui::card(t).id("savings").px(px(20.)).py(px(14.)).child(head.child(inline));
        }
        head = head.mb(px(14.));
        let mut row = div().flex().flex_row().gap(px(16.));
        for (n, (ic, label, big, up, bad)) in stats.into_iter().enumerate() {
            row = row.child(
                div()
                    .id(("saving", n))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.))
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(38.))
                            .flex_none()
                            .rounded(px(8.))
                            .bg(t.accent_soft)
                            .child(icon(ic, 20., t.accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .font_family(t.title_font)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(24.))
                                    .line_height(px(28.))
                                    .text_color(if bad { t.warn } else { t.text })
                                    .child(big),
                            )
                            .when_some(up, |d, up| d.child(div().text_size(px(12.)).text_color(t.muted).child(up))),
                    )
                    .tooltip(tip(label)),
            );
        }
        let mut card = ui::card(t).id("savings").child(head).child(row);
        if rows.iter().any(|r| r.info.id == sensei_core::tweaks::ids::FPS_CAP && r.value() > 120) {
            card = card.child(div().mt(px(14.)).child(ui::notice(
                Tone::Warn,
                "Your frame cap is above 120 fps. Uncapped, the game used 2.6× the CPU and 2.5× the GPU in our test. Cap at 60 on a low-end PC.",
                t,
            )));
        }
        card
    }

    fn tweak_row(&mut self, row: &TweakRow, first: bool, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let id = row.info.id;
        let lock = self.tweak_lock(id);
        let disabled = lock.is_some() || row.busy || (row.preexisting() && !row.resettable);
        let control: AnyElement = match row.info.range {
            Some((min, max, step, _)) => {
                let focus = self.slider_focus(id, cx);
                let v = row.value();
                let view = cx.entity().downgrade();
                Slider { id: SharedString::from(format!("slider-{id}")), value: v, min, max, step, disabled, readout: readout(id, v).into() }
                    .render(&focus, window, t, move |v, phase, _, cx| {
                        let _ = view.update(cx, |this, cx| this.slide_tweak(id, v, phase, cx));
                    })
                    .into_any_element()
            }
            None => ui::toggle(SharedString::from(format!("toggle-{id}")), row.on(), disabled, t, cx.listener(move |this, _, _, cx| this.toggle_tweak(id, cx)))
                .into_any_element(),
        };
        let undo = (row.undo && lock.is_none() && !row.busy).then(|| {
            ui::icon_button(SharedString::from(format!("undo-{id}")), "arrow-counter-clockwise", "Undo this change", t, cx.listener(move |this, _, _, cx| this.revert_tweak(id, cx)))
                .into_any_element()
        });
        let tag = saving_tag(row, t);
        let mut r = Row::new(row.info.title)
            .icon(row.info.icon, t)
            .first(first)
            .title_extra(div().text_size(px(12.)).text_color(t.faint).child(category_label(row.info.category)))
            .summary(row.info.summary)
            .control(CONTROL_W, control)
            .trailing(undo)
            .dim(row.unavailable().is_some());
        if let Some(tag) = tag {
            r = r.title_extra(tag);
        }
        let mut row_note = None;
        // Tags only for the exceptions: everything else on this page is online-safe.
        if !row.online_safe() {
            r = r.title_extra(ui::safety_tag(SharedString::from(format!("safety-{id}")), false, t));
        }
        if row.info.needs_admin {
            r = r.title_extra(
                div()
                    .id(SharedString::from(format!("admin-{id}")))
                    .child(icon("shield", 15., t.muted))
                    .tooltip(tip("Needs administrator rights. Windows asks when you turn it on.")),
            );
        }
        if let Some(l) = lock {
            row_note = Some((l, t.warn));
        } else if let TweakState::Partial(reason) = &row.state {
            row_note = Some((reason.clone(), t.warn));
        } else if row.busy {
            row_note = Some(("Working...".to_string(), t.muted));
        } else if row.preexisting() && row.resettable {
            let who = if row.info.category == Category::System { "Windows'" } else { "the game's" };
            row_note = Some((format!("Already set on this PC (not by SenseiDE). Turning it off puts back {who} default."), t.muted));
        } else if row.preexisting() {
            row_note = Some(("Already set on this PC (not by SenseiDE), and its original value is unknown, so SenseiDE leaves it as is.".to_string(), t.muted));
        }
        if let Some((n, c)) = row_note {
            r = r.note(n, c);
        }
        r.render(t).into_any_element()
    }
}
