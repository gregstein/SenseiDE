//! A compact history line drawn as thin bars (newest on the right). A gap is a lost reading.

use crate::theme::Theme;
use gpui::{div, prelude::*, px, Div, Hsla};

/// `values` oldest first, scaled so `max` fills the height. `slots` fixes the bar count so
/// lines of different lengths line up.
pub fn spark(values: &[Option<f32>], max: f32, slots: usize, height: f32, color: Hsla, t: &Theme) -> Div {
    let max = max.max(1.0);
    let pad = slots.saturating_sub(values.len());
    let start = values.len().saturating_sub(slots);
    let mut row = div().flex().flex_row().items_end().gap(px(2.)).h(px(height));
    for _ in 0..pad {
        row = row.child(div().flex_1().h(px(2.)).rounded(px(1.)).bg(t.text.opacity(0.06)));
    }
    for v in &values[start..] {
        row = row.child(match v {
            Some(v) => div().flex_1().h(px((v / max).clamp(0.04, 1.0) * height)).rounded(px(1.)).bg(color),
            None => div().flex_1().h(px(height)).rounded(px(1.)).bg(t.bad.opacity(0.25)),
        });
    }
    row
}
