//! What comes up over a screen.

use gpui::{Div, SharedString, Stateful, div, prelude::*, px};

use super::look::*;

/// What darkens the screen behind a panel.
pub fn shade(strength: f32) -> Stateful<Div> {
    div()
        .id("shade")
        .absolute()
        .size_full()
        .occlude()
        .bg(c(WELL).opacity(0.6 * strength))
}

/// A panel at the bottom edge, over the keyboard if there is one.
pub fn from_below(keyboard: f32) -> Div {
    div()
        .absolute()
        .left(px(0.))
        .w_full()
        .pb(px(32. + keyboard))
        .rounded_t(px(28.))
        .bg(c(SHEET))
        .occlude()
}

/// What a panel asks, and in smaller letters what comes of it.
pub fn question(title: impl Into<SharedString>, text: Option<SharedString>) -> Div {
    div()
        .px(px(24.))
        .pt(px(28.))
        .pb(px(24.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .text_center()
        .child(
            div()
                .text_size(px(19.))
                .line_height(px(25.))
                .child(title.into()),
        )
        .children(text.map(|text| {
            div()
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(c(SOFT))
                .child(text)
        }))
}

/// Two buttons of one width next to each other.
pub fn pair(left: Stateful<Div>, right: Stateful<Div>) -> Div {
    div()
        .px(px(16.))
        .flex()
        .gap(px(8.))
        .child(left.flex_1())
        .child(right.flex_1())
}

/// A panel over the whole screen, `down` from its place.
pub fn full(down: f32, height: f32) -> Div {
    div()
        .absolute()
        .left(px(0.))
        .top(px(down))
        .w_full()
        .h(px(height))
        .bg(c(SHEET))
        .occlude()
}
