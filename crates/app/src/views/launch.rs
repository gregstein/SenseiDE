//! Launch: command-line switches (sensei_core::launch). Play passes them to Steam directly;
//! "Save to Steam" also writes them into Steam's LaunchOptions (Steam must be closed).

use crate::app::SenseiApp;
use crate::theme::{Theme, RADIUS, T_BODY, T_SMALL, T_TITLE};
use crate::ui::{self, Btn, Kind, Row, Tone};
use gpui::{div, prelude::*, px, AnyElement, ClipboardItem, Context, FontWeight, SharedString};
use sensei_core::Safety;

impl SenseiApp {
    fn toggle_switch(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(s) = self.model.launch.switches.get_mut(i) else { return };
        s.enabled = !s.enabled;
        let (name, on) = (s.switch.clone(), s.enabled);
        cx.notify();
        if self.engine.is_some() {
            self.live(None, cx, move |e| e.set_switch(&name, on).map(|_| String::new()));
        }
    }

    fn save_launch_options(&mut self, cx: &mut Context<Self>) {
        if self.engine.is_some() {
            let own = self.model.launch.other_options.clone();
            self.live(None, cx, move |e| e.write_launch_options(&own).map(|_| "Saved to Steam. Undo it from Undo history.".to_string()));
        } else {
            self.show_toast(Tone::Good, "Saved. Steam uses them the next time you press Play.", cx);
        }
    }

    pub fn render_launch(&mut self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let l = &self.model.launch;
        let preview = l.preview();
        let steam_running = l.steam_running;
        let shown = if preview.is_empty() { "(no launch options)".to_string() } else { preview.clone() };
        let busy = self.pending > 0;
        let options_card = ui::card(t)
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(0.))
                            .child(div().text_size(px(T_TITLE)).font_weight(FontWeight::SEMIBOLD).child("Launch options"))
                            .child(div().text_size(px(T_SMALL)).text_color(t.muted).child("Play uses these. Saving them to Steam also applies them when you start the game from Steam.")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_none()
                            .gap(px(8.))
                            .when(l.saved, |d| {
                                d.child(Btn::new("launch-undo", Kind::Ghost).icon("arrow-counter-clockwise").label("Undo").disabled(steam_running || busy).render(
                                    t,
                                    cx.listener(|this, _, _, cx| this.revert_tweak(sensei_core::launch::LAUNCH_OPTIONS_TWEAK, cx)),
                                ))
                            })
                            .child(Btn::new("launch-copy", Kind::Secondary).icon("copy").label("Copy").render(
                                t,
                                cx.listener({
                                    let p = preview.clone();
                                    move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(p.clone()));
                                        this.show_toast(Tone::Good, "Launch options copied.", cx);
                                    }
                                }),
                            ))
                            .child(Btn::new("launch-write", Kind::Primary).label("Save to Steam").disabled(steam_running || busy || self.model.game.dir.is_none()).render(
                                t,
                                cx.listener(|this, _, _, cx| this.save_launch_options(cx)),
                            )),
                    ),
            )
            .child(
                div()
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(RADIUS))
                    .bg(t.base)
                    .border_1()
                    .border_color(t.border)
                    .font_family(t.mono)
                    .text_size(px(T_BODY))
                    .text_color(if preview.is_empty() { t.faint } else { t.text })
                    .child(shown),
            )
            .child(div().text_size(px(T_SMALL)).text_color(t.muted).child(match &l.steam_options {
                Some(o) if !o.trim().is_empty() => format!("Steam has now: {o}"),
                _ => "Steam has no launch options set now.".to_string(),
            }))
            .when(!l.other_options.is_empty(), |d| {
                d.child(div().text_size(px(T_SMALL)).text_color(t.muted).child(format!("Options you added yourself are kept: {}", l.other_options)))
            })
            .when(steam_running, |d| {
                d.child(div().text_size(px(T_SMALL)).text_color(t.warn).child("Close Steam to save: it overwrites its settings file when it exits."))
            });

        let rows: Vec<AnyElement> = l
            .switches
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let online = matches!(s.safety, Safety::RenderOnly | Safety::SystemOnly);
                Row::new(s.title.clone())
                    .icon("rocket", t)
                    .first(i == 0)
                    .title_extra(div().font_family(t.mono).text_size(px(T_SMALL)).text_color(t.faint).child(s.switch.clone()))
                    .summary(s.summary.clone())
                    .meta(100., vec![ui::safety_tag(SharedString::from(format!("sw-safe-{i}")), online, t).into_any_element()])
                    .control(36., ui::toggle(SharedString::from(format!("sw-{i}")), s.enabled, false, t, cx.listener(move |this, _, _, cx| this.toggle_switch(i, cx))))
                    .render(t)
                    .into_any_element()
            })
            .collect();

        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header("Launch", "Switches the game reads when it starts.", None, t))
            .child(ui::notice(Tone::Accent, "AoE2:DE ignores most old launch switches in current builds. SenseiDE only lists the ones that still work.", t))
            .child(options_card);
        if let Some(n) = &self.model.notes.launch {
            page = page.child(ui::notice(Tone::Warn, format!("Could not read Steam's launch options: {n}"), t));
        }
        page.child(
            div()
                .flex()
                .flex_col()
                .child(ui::section_label("Switches", None, t))
                .child(if rows.is_empty() { ui::notice(Tone::Neutral, "No switches available.", t) } else { ui::list_card(t, rows) }),
        )
        .into_any_element()
    }
}
