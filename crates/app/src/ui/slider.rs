//! Value slider with a numeric readout. Click or drag on the track, or focus it (Tab / click)
//! and use the arrow keys (Home/End jump to the ends, PageUp/PageDown move 5 steps).
//!
//! `on_change` gets [`SliderPhase::Preview`] while the pointer is down (update the readout
//! only) and [`SliderPhase::Commit`] on release or on a key press (apply the value).

use crate::theme::{Theme, RADIUS, T_SMALL};
use gpui::{
    canvas, div, prelude::*, px, App, Bounds, Div, EmptyView, FocusHandle, MouseButton, Pixels, Point, SharedString, Window,
};
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderPhase {
    Preview,
    Commit,
}

/// The drag payload; carries the slider id so other sliders ignore the drag.
struct SliderDrag(SharedString);

pub struct Slider {
    pub id: SharedString,
    pub value: i64,
    pub min: i64,
    pub max: i64,
    pub step: i64,
    pub disabled: bool,
    /// Text shown in the readout box (e.g. "70 %").
    pub readout: SharedString,
}

const TRACK_W: f32 = 136.;
const THUMB: f32 = 14.;

impl Slider {
    fn snap(&self, v: f64) -> i64 {
        let step = self.step.max(1) as f64;
        let snapped = (((v - self.min as f64) / step).round() * step) as i64 + self.min;
        snapped.clamp(self.min, self.max)
    }

    fn value_at(&self, x: Pixels, b: Bounds<Pixels>) -> i64 {
        let left = f32::from(b.origin.x) + THUMB / 2.;
        let width = (f32::from(b.size.width) - THUMB).max(1.);
        let frac = ((f32::from(x) - left) / width).clamp(0., 1.) as f64;
        self.snap(self.min as f64 + frac * (self.max - self.min) as f64)
    }

    pub fn render(
        self,
        focus: &FocusHandle,
        window: &Window,
        t: &Theme,
        on_change: impl Fn(i64, SliderPhase, &mut Window, &mut App) + 'static,
    ) -> Div {
        let on_change = Rc::new(on_change);
        let focused = focus.is_focused(window);
        let span = (self.max - self.min).max(1) as f32;
        let frac = ((self.value - self.min) as f32 / span).clamp(0., 1.);
        let thumb_x = frac * (TRACK_W - THUMB);
        let bounds: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
        let this = Rc::new(self);

        let track = div()
            .absolute()
            .left(px(THUMB / 2.))
            .right(px(THUMB / 2.))
            .top(px(8.))
            .h(px(4.))
            .rounded(px(2.))
            .bg(t.border)
            .child(div().h_full().w(px(thumb_x)).rounded(px(2.)).bg(if this.disabled { t.muted } else { t.accent }));
        let thumb = div()
            .absolute()
            .top(px(3.))
            .left(px(thumb_x))
            .size(px(THUMB))
            .rounded(px(THUMB / 2.))
            .bg(gpui::white())
            .border_2()
            .border_color(if this.disabled { t.muted } else { t.accent });
        let ring = focused.then(|| {
            div().absolute().top(px(0.)).left(px(thumb_x - 3.)).size(px(THUMB + 6.)).rounded(px((THUMB + 6.) / 2.)).bg(t.accent_soft)
        });
        let rec = bounds.clone();
        let mut hit = div()
            .id(this.id.clone())
            .relative()
            .flex_none()
            .w(px(TRACK_W))
            .h(px(20.))
            .child(canvas(move |b, _, _| rec.set(Some(b)), |_, _, _, _| {}).absolute().size_full())
            .child(track)
            .children(ring)
            .child(thumb);

        if !this.disabled {
            let (s1, s2, s3, s4, s5) = (this.clone(), this.clone(), this.clone(), this.clone(), this.clone());
            let (c1, c2, c3, c4, c5) = (on_change.clone(), on_change.clone(), on_change.clone(), on_change.clone(), on_change.clone());
            let f = focus.clone();
            let b1 = bounds.clone();
            let id = this.id.clone();
            hit = hit
                .cursor_pointer()
                .track_focus(focus)
                .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
                    window.focus(&f);
                    if let Some(b) = b1.get() {
                        c1(s1.value_at(ev.position.x, b), SliderPhase::Preview, window, cx);
                    }
                })
                .on_drag(SliderDrag(id.clone()), |_, _: Point<Pixels>, _, cx| cx.new(|_| EmptyView))
                .on_drag_move::<SliderDrag>(move |ev, window, cx| {
                    if ev.drag(cx).0 == s2.id {
                        c2(s2.value_at(ev.event.position.x, ev.bounds), SliderPhase::Preview, window, cx);
                    }
                })
                // Commit on release anywhere. The app ignores commits that match the applied
                // value, so a release over another slider is harmless.
                .on_mouse_up(MouseButton::Left, move |_, window, cx| c3(s3.value, SliderPhase::Commit, window, cx))
                .on_mouse_up_out(MouseButton::Left, move |_, window, cx| c5(s5.value, SliderPhase::Commit, window, cx))
                .on_key_down(move |ev, window, cx| {
                    let s = &s4;
                    let v = match ev.keystroke.key.as_str() {
                        "left" | "down" => s.value - s.step,
                        "right" | "up" => s.value + s.step,
                        "pagedown" => s.value - s.step * 5,
                        "pageup" => s.value + s.step * 5,
                        "home" => s.min,
                        "end" => s.max,
                        _ => return,
                    };
                    cx.stop_propagation();
                    let v = v.clamp(s.min, s.max);
                    if v != s.value {
                        c4(v, SliderPhase::Commit, window, cx);
                    }
                });
        } else {
            hit = hit.opacity(0.45);
        }

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.))
            .child(hit)
            .child(
                div()
                    .flex_none()
                    .w(px(56.))
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(RADIUS))
                    .border_1()
                    .border_color(if focused { t.accent } else { t.border })
                    .bg(t.raised)
                    .text_size(px(T_SMALL))
                    .text_color(t.text)
                    .child(this.readout.clone()),
            )
    }
}
