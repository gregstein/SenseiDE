//! Hotkeys & Options: hotkey profiles (Player.nfp) and AdditionalOptions.aop records
//! (sensei_core::profile). Writes are refused while the game runs.

use crate::app::SenseiApp;
use crate::model::OptionRow;
use crate::theme::Theme;
use crate::ui::{self, Btn, Kind, Row, Slider, SliderPhase, Tone};
use gpui::{div, prelude::*, px, AnyElement, Context, PathPromptOptions, SharedString, Window};

/// Labels for small numeric ranges (the game stores plain numbers).
const SMALL: [&str; 4] = ["0", "1", "2", "3"];

impl SenseiApp {
    fn use_hotkeys(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(p) = self.model.hotkeys.get(i) else { return };
        let (name, file) = (p.name.clone(), p.file.clone());
        if self.engine.is_some() {
            self.live(None, cx, move |e| e.use_hotkeys(&file).map(|_| format!("Hotkey profile \"{name}\" is now active.")));
        } else {
            for (j, p) in self.model.hotkeys.iter_mut().enumerate() {
                p.active = i == j;
            }
            self.show_toast(Tone::Good, format!("Hotkey profile \"{name}\" is now active."), cx);
        }
    }

    fn import_hotkeys(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Import".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(src) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                if this.engine.is_some() {
                    this.live(None, cx, move |e| e.import_hotkeys(&src).map(|n| format!("Imported as \"{n}\".")));
                } else {
                    this.show_toast(Tone::Good, "Demo mode: the file would be imported.", cx);
                }
            });
        })
        .detach();
    }

    fn set_option(&mut self, key: String, v: i64, cx: &mut Context<Self>) {
        let Some(o) = self.model.options.iter_mut().find(|o| o.key == key) else { return };
        if o.value == Some(v) {
            return;
        }
        o.value = Some(v);
        cx.notify();
        if self.engine.is_some() {
            self.live(None, cx, move |e| e.set_option(&key, v).map(|_| String::new()));
        } else if let Some(o) = self.model.options.iter_mut().find(|o| o.key == key) {
            o.undo = true;
        }
    }

    fn option_control(&mut self, o: &OptionRow, locked: bool, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> (f32, AnyElement) {
        let key = o.key.clone();
        let Some(v) = o.value else {
            return (120., div().text_size(px(12.)).text_color(t.faint).child("Not in your file").into_any_element());
        };
        if o.toggle {
            let k = key.clone();
            return (36., ui::toggle(SharedString::from(format!("opt-{key}")), v == 1, locked, t, cx.listener(move |this, _, _, cx| this.set_option(k.clone(), 1 - v, cx))).into_any_element());
        }
        if o.max - o.min <= 3 && o.min >= 0 {
            let labels = &SMALL[o.min as usize..=o.max as usize];
            let view = cx.entity().downgrade();
            let min = o.min;
            let el = ui::segmented(format!("opt-seg-{key}"), labels, (v - o.min) as usize, t, move |i, _, cx| {
                let k = key.clone();
                let _ = view.update(cx, |this, cx| this.set_option(k, min + i as i64, cx));
            });
            return (160., if locked { el.opacity(0.45).into_any_element() } else { el.into_any_element() });
        }
        let focus = self.slider_focus(&format!("opt-{key}"), cx);
        let view = cx.entity().downgrade();
        let shown = v;
        let el = Slider { id: SharedString::from(format!("opt-slider-{key}")), value: shown, min: o.min, max: o.max, step: 1, disabled: locked, readout: shown.to_string().into() }
            .render(&focus, window, t, move |nv, phase, _, cx| {
                let k = key.clone();
                let _ = view.update(cx, |this, cx| {
                    if phase == SliderPhase::Preview {
                        if let Some(o) = this.model.options.iter_mut().find(|o| o.key == k) {
                            o.value = Some(nv);
                        }
                        cx.notify();
                    } else {
                        // Commit: write the value shown now (set_option skips equal values,
                        // so force the write by comparing against the file on reload).
                        if this.engine.is_some() {
                            this.live(None, cx, move |e| e.set_option(&k, nv).map(|_| String::new()));
                        }
                    }
                });
            });
        (204., el.into_any_element())
    }

    pub fn render_options(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let locked = self.model.game.running;
        let busy = self.pending > 0;
        let hotkeys = self.model.hotkeys.clone();
        let profiles: Vec<AnyElement> = hotkeys
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let control: AnyElement = if p.active {
                    ui::pill("In use", Tone::Accent, t).into_any_element()
                } else {
                    Btn::new(SharedString::from(format!("hk-{i}")), Kind::Secondary)
                        .label("Use")
                        .compact()
                        .disabled(locked || busy)
                        .render(t, cx.listener(move |this, _, _, cx| this.use_hotkeys(i, cx)))
                        .into_any_element()
                };
                Row::new(p.name.clone()).icon("keyboard", t).first(i == 0).summary(p.detail.clone()).control(80., control).render(t).into_any_element()
            })
            .collect();

        let options = self.model.options.clone();
        let mut option_rows: Vec<AnyElement> = Vec::new();
        for (i, o) in options.iter().enumerate() {
            let (w, control) = self.option_control(o, locked, t, window, cx);
            let undo = (o.undo && !locked).then(|| {
                let id = format!("{}{}", sensei_core::profile::AOP_TWEAK_PREFIX, o.key);
                ui::icon_button(SharedString::from(format!("opt-undo-{i}")), "arrow-counter-clockwise", "Undo this change", t, cx.listener(move |this, _, _, cx| this.revert_tweak(&id, cx)))
                    .into_any_element()
            });
            let mut r = Row::new(o.title.clone()).icon("sliders", t).first(i == 0).control(w, control).trailing(undo);
            if !o.summary.is_empty() {
                r = r.summary(o.summary.clone());
            }
            option_rows.push(r.render(t).into_any_element());
        }

        let section = |label: &'static str, aside: Option<AnyElement>, rows: Vec<AnyElement>, empty: &'static str| {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_end()
                        .justify_between()
                        .child(ui::section_label(label, None, t))
                        .children(aside.map(|a| div().pb(px(6.)).child(a))),
                )
                .child(if rows.is_empty() { ui::notice(Tone::Neutral, empty, t) } else { ui::list_card(t, rows) })
        };

        let import = Btn::new("hk-import", Kind::Ghost)
            .icon("folder-open")
            .label("Import...")
            .compact()
            .disabled(locked || busy || (self.engine.is_none() && !self.model.demo))
            .render(t, cx.listener(|this, _, _, cx| this.import_hotkeys(cx)))
            .into_any_element();

        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(ui::page_header("Hotkeys & Options", "Switch hotkey profiles and set game options. Every change can be undone.", None, t));
        if locked {
            page = page.child(ui::notice(Tone::Warn, "Close the game to change these: it rewrites its profile files when it exits.", t));
        }
        if let Some(n) = &self.model.notes.profile {
            page = page.child(ui::notice(Tone::Warn, n.clone(), t));
        }
        page.child(section("Hotkey profile", Some(import), profiles, "No hotkey profiles found."))
            .child(section("Game options", None, option_rows, "No options file found yet. Start the game once."))
            .into_any_element()
    }
}
