//! Mods: searchable, multi-select list with Export / Make offline copy / Delete
//! (sensei_core::mods).

use crate::app::SenseiApp;
use crate::model::{format_size, ModSource};
use crate::theme::{Theme, T_SMALL};
use crate::ui::{self, Btn, Kind, Row, Tone};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString, Window};

/// Thumbnail slot in the list (16:9).
const THUMB_W: f32 = 112.;
const THUMB_H: f32 = 63.;

impl SenseiApp {
    fn visible_mods(&self, cx: &gpui::App) -> Vec<usize> {
        let q = self.mod_search.read(cx).text().to_lowercase();
        self.model
            .mods
            .iter()
            .enumerate()
            .filter(|(_, m)| q.is_empty() || m.name.to_lowercase().contains(&q) || m.author.to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect()
    }

    fn selected_mods(&self) -> Vec<String> {
        self.model.mods.iter().filter(|m| m.selected).map(|m| m.id.clone()).collect()
    }

    fn mods_action(&mut self, verb: &'static str, cx: &mut Context<Self>) {
        let paths = self.selected_mods();
        let n = paths.len();
        if n == 0 {
            return;
        }
        let what = if n == 1 { "1 mod".to_string() } else { format!("{n} mods") };
        if self.engine.is_none() {
            match verb {
                "export" => self.show_toast(Tone::Good, format!("Exported {what} to a zip file."), cx),
                "offline" => self.show_toast(Tone::Good, format!("Made an offline copy of {what}. It keeps working without Steam."), cx),
                _ => {
                    self.model.mods.retain(|m| !m.selected);
                    self.confirm_delete = false;
                    self.show_toast(Tone::Good, format!("Moved {what} to the Recycle Bin."), cx);
                }
            }
            return;
        }
        match verb {
            "export" => {
                let dir = std::env::var("USERPROFILE").map(|p| std::path::PathBuf::from(p).join("Documents")).unwrap_or_default();
                let rx = cx.prompt_for_new_path(&dir, Some("AoE2 mods.zip"));
                cx.spawn(async move |this, cx| {
                    let Ok(Ok(Some(mut path))) = rx.await else { return };
                    if path.extension().is_none() {
                        path.set_extension("zip");
                    }
                    let _ = this.update(cx, |this, cx| {
                        this.live(None, cx, move |e| e.export_mods(&paths, &path).map(|_| format!("Exported {what} to {}.", path.display())));
                    });
                })
                .detach();
            }
            "offline" => self.live(None, cx, move |e| {
                let (made, skipped) = e.offline_copies(&paths)?;
                Ok(match (made, skipped) {
                    (0, _) => "Those are local mods already; nothing to copy.".to_string(),
                    (m, 0) => format!("Made {m} offline copies. They keep working without Steam."),
                    (m, s) => format!("Made {m} offline copies; {s} local mod(s) skipped."),
                })
            }),
            _ => {
                self.confirm_delete = false;
                for m in self.model.mods.iter_mut() {
                    m.selected = false;
                }
                self.live(None, cx, move |e| e.delete_mods(&paths).map(|_| format!("Moved {what} to the Recycle Bin.")));
            }
        }
    }

    pub fn render_mods(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let visible = self.visible_mods(cx);
        let selected = self.model.mods.iter().filter(|m| m.selected).count();
        let total: u64 = self.model.mods.iter().map(|m| m.size).sum();
        let all_visible_selected = !visible.is_empty() && visible.iter().all(|i| self.model.mods[*i].selected);
        let none = selected == 0;

        let toolbar = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .child(div().w(px(280.)).child(ui::search_field(&self.mod_search, window, cx, t)))
            .child(div().flex_1())
            .child(div().text_size(px(T_SMALL)).text_color(t.muted).mr(px(8.)).child(if none { "None selected".to_string() } else { format!("{selected} selected") }))
            .child(Btn::new("mods-export", Kind::Secondary).icon("export").label("Export").disabled(none || self.pending > 0).render(t, cx.listener(|this, _, _, cx| this.mods_action("export", cx))))
            .child(Btn::new("mods-offline", Kind::Secondary).icon("copy").label("Make offline copy").disabled(none || self.pending > 0).render(t, cx.listener(|this, _, _, cx| this.mods_action("offline", cx))))
            .child(Btn::new("mods-delete", Kind::Danger).icon("trash").label("Delete").disabled(none || self.confirm_delete).render(t, cx.listener(|this, _, _, cx| {
                this.confirm_delete = true;
                cx.notify();
            })));

        let vis = visible.clone();
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(16.))
            .px(px(20.))
            .h(px(40.))
            .bg(t.raised.opacity(0.5))
            .text_size(px(T_SMALL))
            .font_family(t.title_font).font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(t.muted)
            .child(ui::checkbox("mods-all", all_visible_selected, t, cx.listener(move |this, _, _, cx| {
                let to = !vis.iter().all(|i| this.model.mods[*i].selected);
                for i in &vis {
                    this.model.mods[*i].selected = to;
                }
                cx.notify();
            })))
            .child(div().w(px(THUMB_W)))
            .child(div().flex_1().child("Name"))
            .child(div().w(px(96.)).flex().justify_end().child("Source"))
            .child(div().w(px(80.)).flex().justify_end().child("Size"));

        let mut rows: Vec<AnyElement> = vec![header.into_any_element()];
        for i in visible.iter().copied() {
            let m = &self.model.mods[i];
            let thumb: AnyElement = match &m.thumb {
                Some(p) => gpui::img(p.clone()).w(px(THUMB_W)).h(px(THUMB_H)).rounded(px(4.)).object_fit(gpui::ObjectFit::Cover).into_any_element(),
                None => div()
                    .w(px(THUMB_W))
                    .h(px(THUMB_H))
                    .rounded(px(4.))
                    .bg(t.raised)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(crate::icons::icon("puzzle-piece", 22., t.faint))
                    .into_any_element(),
            };
            let off = m.enabled == Some(false);
            let lead = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(16.))
                .child(ui::checkbox(SharedString::from(format!("mod-{}", m.id)), m.selected, t, cx.listener(move |this, _, _, cx| {
                    this.model.mods[i].selected = !this.model.mods[i].selected;
                    cx.notify();
                })))
                .child(div().flex_none().when(off, |d| d.opacity(0.5)).child(thumb));
            let mut row = Row::new(m.name.clone()).lead(lead).summary(if m.author.is_empty() { "Unknown author".to_string() } else { format!("by {}", m.author) });
            if off {
                row = row.title_extra(ui::pill("Off in game", Tone::Neutral, t));
            }
            rows.push(
                row.meta(96., vec![ui::pill(if m.source == ModSource::Subscribed { "Subscribed" } else { "Local" }, Tone::Neutral, t).into_any_element()])
                    .control(80., div().text_size(px(T_SMALL)).text_color(t.muted).child(format_size(m.size)))
                    .render(t)
                    .into_any_element(),
            );
        }

        let confirm = (self.confirm_delete && !none).then(|| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.))
                .px(px(16.))
                .py(px(10.))
                .rounded(px(crate::theme::RADIUS))
                .bg(t.tint(t.bad))
                .border_1()
                .border_color(t.bad.opacity(0.35))
                .child(crate::icons::icon("trash", 16., t.bad))
                .child(div().flex_1().text_size(px(crate::theme::T_BODY)).child(format!(
                    "Move {} to the Recycle Bin? Subscribed mods may download again unless you unsubscribe in the game.",
                    if selected == 1 { "1 mod".to_string() } else { format!("{selected} mods") }
                )))
                .child(Btn::new("mods-del-no", Kind::Ghost).label("Cancel").compact().render(t, cx.listener(|this, _, _, cx| {
                    this.confirm_delete = false;
                    cx.notify();
                })))
                .child(Btn::new("mods-del-yes", Kind::Danger).label("Move to Recycle Bin").compact().render(t, cx.listener(|this, _, _, cx| this.mods_action("delete", cx))))
        });
        let list = if let Some(n) = &self.model.notes.mods {
            ui::notice(Tone::Warn, n.clone(), t)
        } else if self.model.mods.is_empty() {
            ui::notice(Tone::Neutral, "No mods found in your profile folder.", t)
        } else if visible.is_empty() {
            ui::notice(Tone::Neutral, "No mod matches that search.", t)
        } else {
            ui::list_card(t, rows)
        };

        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(ui::page_header(
                "Mods",
                format!("{} mods, {} on disk. Deleting moves them to the Recycle Bin.", self.model.mods.len(), format_size(total)),
                None,
                t,
            ))
            .child(div().pt(px(8.)).child(toolbar))
            .children(confirm)
            .child(list)
            .into_any_element()
    }
}
