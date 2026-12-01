//! A visible scroll bar for a scrolling area, so it is obvious that a page goes on below the
//! fold. It reads the area's [`ScrollHandle`] (the layout of the last frame, which is what is
//! on screen) and is placed over the area's right edge by the caller.
//!
//! Drag the thumb, or click the track to jump there. Hidden when everything fits.

use crate::theme::Theme;
use gpui::{canvas, div, prelude::*, px, AnyElement, Bounds, EmptyView, MouseButton, Pixels, Point, ScrollHandle, SharedString};
use std::cell::Cell;
use std::rc::Rc;

pub const W_SCROLLBAR: f32 = 12.;
const MIN_THUMB: f32 = 36.;

/// Drag payload: which bar is being dragged.
struct ThumbDrag(SharedString);

/// Geometry from the handle: (viewport height, max scroll, current scroll), all >= 0.
fn metrics(h: &ScrollHandle) -> (f32, f32, f32) {
    let view = f32::from(h.bounds().size.height);
    let max = f32::from(h.max_offset().height).max(0.);
    let cur = (-f32::from(h.offset().y)).clamp(0., max);
    (view, max, cur)
}

fn thumb_len(view: f32, max: f32, track: f32) -> f32 {
    (track * view / (view + max)).clamp(MIN_THUMB.min(track), track)
}

/// Scroll so the thumb's top sits at `y` (window coordinates) on a track at `b`.
fn scroll_to(h: &ScrollHandle, b: Bounds<Pixels>, y: f32) {
    let (view, max, _) = metrics(h);
    let track = f32::from(b.size.height);
    let len = thumb_len(view, max, track);
    let room = (track - len).max(1.);
    let frac = ((y - f32::from(b.origin.y)) / room).clamp(0., 1.);
    let cur = h.offset();
    h.set_offset(Point { x: cur.x, y: px(-(frac * max)) });
}

pub fn scrollbar(id: impl Into<SharedString>, handle: &ScrollHandle, t: &Theme) -> Option<AnyElement> {
    let (view, max, cur) = metrics(handle);
    if max < 1. || view < 1. {
        return None;
    }
    let id: SharedString = id.into();
    let pad = 4.;
    let track = view - 2. * pad;
    let len = thumb_len(view, max, track);
    let top = (track - len) * (cur / max);
    let bounds: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));

    let (thumb_bg, thumb_hover) = (t.text.opacity(0.28), t.text.opacity(0.45));
    let thumb = div()
        .id(SharedString::from(format!("{id}-thumb")))
        .absolute()
        .top(px(top))
        .left(px(3.))
        .w(px(W_SCROLLBAR - 6.))
        .h(px(len))
        .rounded(px((W_SCROLLBAR - 6.) / 2.))
        .bg(thumb_bg)
        .hover(move |s| s.bg(thumb_hover))
        .cursor_pointer()
        .on_drag(ThumbDrag(id.clone()), |_, _: Point<Pixels>, _, cx| cx.new(|_| EmptyView))
        // The thumb would otherwise also count as a click on the track.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

    let rec = bounds.clone();
    let (h1, h2) = (handle.clone(), handle.clone());
    let b1 = bounds.clone();
    let drag_id = id.clone();
    Some(
        div()
            .id(id)
            .absolute()
            .top(px(pad))
            .right(px(2.))
            .w(px(W_SCROLLBAR))
            .h(px(track))
            .rounded(px(W_SCROLLBAR / 2.))
            .hover(|s| s.bg(gpui::black().opacity(0.04)))
            .child(canvas(move |b, _, _| rec.set(Some(b)), |_, _, _, _| {}).absolute().size_full())
            .child(thumb)
            .on_mouse_down(MouseButton::Left, move |ev, window, _| {
                if let Some(b) = b1.get() {
                    // Centre the thumb on the click.
                    let (view, max, _) = metrics(&h1);
                    let len = thumb_len(view, max, f32::from(b.size.height));
                    scroll_to(&h1, b, f32::from(ev.position.y) - len / 2.);
                    window.refresh();
                }
            })
            .on_drag_move::<ThumbDrag>(move |ev, window, cx| {
                if ev.drag(cx).0 != drag_id {
                    return;
                }
                let (view, max, _) = metrics(&h2);
                let len = thumb_len(view, max, f32::from(ev.bounds.size.height));
                scroll_to(&h2, ev.bounds, f32::from(ev.event.position.y) - len / 2.);
                window.refresh();
            })
            .into_any_element(),
    )
}
