//! Custom title bar. GPUI 0.2.2 does not implement window moving on Windows, so dragging and
//! the min/max/close buttons go straight to Win32 (same approach as Agecraft).

use crate::icons::icon;
use crate::theme::{Theme, H_TITLEBAR};
use gpui::{div, prelude::*, px, Div, MouseButton, Window};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetActiveWindow, ReleaseCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsZoomed, PostMessageW, ShowWindow, HTCAPTION, SC_MOVE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, WM_SYSCOMMAND,
};

fn hwnd() -> HWND {
    // SAFETY: plain query; our window is the active one when it is clicked.
    unsafe { GetActiveWindow() }
}

/// Hands a held left button over to Windows' own move loop.
fn begin_move() {
    let h = hwnd();
    if h.is_null() {
        return;
    }
    // SAFETY: valid window handle. SC_MOVE | HTCAPTION starts the same move loop as grabbing
    // a native caption, anchored at the current cursor.
    unsafe {
        ReleaseCapture();
        PostMessageW(h, WM_SYSCOMMAND, (SC_MOVE | HTCAPTION) as usize, 0);
    }
}

fn toggle_maximize() {
    let h = hwnd();
    if !h.is_null() {
        // SAFETY: valid window handle.
        unsafe { ShowWindow(h, if IsZoomed(h) != 0 { SW_RESTORE } else { SW_MAXIMIZE }) };
    }
}

fn minimize() {
    let h = hwnd();
    if !h.is_null() {
        // SAFETY: valid window handle.
        unsafe { ShowWindow(h, SW_MINIMIZE) };
    }
}

/// Empty space that moves the window; double-click maximizes.
pub fn drag_area() -> Div {
    div().on_mouse_down(MouseButton::Left, |ev, _: &mut Window, _| {
        if ev.click_count >= 2 {
            toggle_maximize();
        } else {
            begin_move();
        }
    })
}

/// Wraps a control placed on a drag area so pressing it does not start a window move
/// (which would swallow the click).
pub fn no_drag(el: impl IntoElement) -> Div {
    div().flex_none().on_mouse_down(MouseButton::Left, |_, _: &mut Window, cx| cx.stop_propagation()).child(el)
}

/// Minimize, maximize and close, 46x36 like native captions, light on the banner.
pub fn window_controls(t: &Theme) -> Div {
    let ctl = |id: &'static str, glyph: &'static str, close: bool| {
        let (raised, bad, text, white) = (t.on_field.opacity(0.12), t.bad, t.on_field, gpui::white());
        div()
            .id(id)
            .group(id)
            .w(px(46.))
            .h(px(H_TITLEBAR))
            .flex()
            .items_center()
            .justify_center()
            .hover(move |s| if close { s.bg(bad) } else { s.bg(raised) })
            .child(icon(glyph, 14., t.on_field_muted).group_hover(id, move |s| s.text_color(if close { white } else { text })))
    };
    div()
        .flex()
        .flex_row()
        .flex_none()
        .h_full()
        .child(ctl("min", "minus", false).on_click(|_, _, _| minimize()))
        .child(ctl("max", "square", false).on_click(|_, _, _| toggle_maximize()))
        .child(ctl("close", "x", true).on_click(|_, window, _| window.remove_window()))
}
