//! Boost: the low-end preset card and every tweak, grouped by category.

use crate::app::SenseiApp;
use crate::icons::icon;
use crate::model::{TweakRow, BOOST_GROUPS};
use crate::theme::{Theme, RADIUS, T_BODY, T_TITLE};
use crate::ui::{self, Btn, Kind, Row, Slider, Tone};
use crate::ui::tooltip::tip;
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString, Window};
use sensei_core::TweakState;

/// Width of the control column (slider + readout), shared by every row for alignment.
const CONTROL_W: f32 = 204.;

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

        let preset = ui::card(t).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(16.))
                .child(
                    div()
                        .flex_none()
                        .size(px(40.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(RADIUS))
                        .bg(gpui::black().opacity(0.4)).border_1().border_color(t.border)
                        .child(icon("gauge", 22., t.accent)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .child(div().text_size(px(T_TITLE)).font_family(t.title_font).child("Low-end preset"))
                                .child(ui::pill(format!("{preset_done} of {preset_total} applied"), if preset_done == preset_total && preset_total > 0 { Tone::Good } else { Tone::Neutral }, t)),
                        )
                        .child(div().text_size(px(T_BODY)).text_color(t.muted).child(
                            "The tweaks that help most in 8-player games on low-end PCs. All are online-safe; your current values are saved first.",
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
                                .label("Apply recommended")
                                .disabled(preset_total == 0)
                                .render(t, cx.listener(|this, _, _, cx| this.apply_preset(cx))),
                        ),
                ),
        );

        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header(
                "Boost",
                "Lighter settings for smoother games. Every tweak here is safe for online play, and each one can be undone on its own.",
                None,
                t,
            ))
            .child(preset);

        if self.model.game.running {
            page = page.child(ui::notice(Tone::Warn, "The game is running. Graphics settings and game files can be changed once it closes; Windows tweaks work now.", t));
        }

        if self.model.tweaks.is_empty() {
            page = page.child(ui::notice(Tone::Neutral, "No tweaks available yet.", t));
        }

        for (cat, label) in BOOST_GROUPS {
            let ids: Vec<usize> = self.model.tweaks.iter().enumerate().filter(|(_, r)| r.info.category == cat).map(|(i, _)| i).collect();
            if ids.is_empty() {
                continue;
            }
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
                    .child(ui::section_label(label, Some(SharedString::from(format!("{on} of {} on", rows.len()))), t))
                    .child(ui::list_card(t, rows)),
            );
        }
        page.into_any_element()
    }

    fn tweak_row(&mut self, row: &TweakRow, first: bool, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let id = row.info.id;
        let lock = self.tweak_lock(id);
        let disabled = lock.is_some() || row.busy || row.preexisting();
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
        let mut r = Row::new(row.info.title)
            .icon(row.info.icon, t)
            .first(first)
            .impact(row.info.impact, t)
            .summary(row.info.summary)
            .control(CONTROL_W, control)
            .trailing(undo)
            .dim(row.unavailable().is_some());
        let mut row_note = None;
        // Tags only for the exceptions: everything else on this page is online-safe.
        if !row.online_safe() {
            r = r.title_extra(ui::safety_tag(SharedString::from(format!("safety-{id}")), false, t));
        }
        if row.info.needs_admin {
            r = r.title_extra(
                div()
                    .id(SharedString::from(format!("admin-{id}")))
                    .child(crate::skin::lock(t, 15.))
                    .tooltip(tip("Needs administrator rights. Windows asks when you turn it on.")),
            );
        }
        if let Some(l) = lock {
            row_note = Some((l, t.warn));
        } else if let TweakState::Partial(reason) = &row.state {
            row_note = Some((reason.clone(), t.warn));
        } else if row.busy {
            row_note = Some(("Working...".to_string(), t.muted));
        } else if row.preexisting() {
            row_note = Some(("Already set on this PC (not by SenseiDE), so there is nothing to undo.".to_string(), t.muted));
        }
        if let Some((n, c)) = row_note {
            r = r.note(n, c);
        }
        r.render(t).into_any_element()
    }
}
