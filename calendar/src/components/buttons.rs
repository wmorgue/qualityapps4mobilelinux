//! What is pressed. All of these are ready for an `on_click`.

use gpui::{Div, ElementId, SharedString, Stateful, Svg, div, prelude::*, px, svg};

use super::look::*;

/// Anything that gives way under a finger.
pub fn press(id: impl Into<ElementId>) -> Stateful<Div> {
    let id = id.into();
    div()
        .id(id.clone())
        .debug_selector(|| id.to_string())
        .cursor_pointer()
        .active(|s| s.opacity(0.55))
}

pub fn sign(icon: &'static str, size: f32, color: u32) -> Svg {
    svg()
        .path(icon)
        .size(px(size))
        .text_color(c(color))
        .flex_none()
}

/// A colour to choose, with a ring around it once it is. Without a colour
/// it is the place for one's own.
pub fn color_dot(id: impl Into<ElementId>, color: Option<u32>, chosen: bool) -> Stateful<Div> {
    let dot = div().size(px(24.)).rounded_full();
    let dot = match color {
        Some(color) => dot.bg(c(color)),
        None => dot
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(c(SOFT))
            .text_size(px(13.))
            .text_color(c(SOFT))
            .child("#"),
    };
    press(id)
        .size(px(46.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(34.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(c(if chosen { INK } else { SHEET }))
                .child(dot),
        )
}

/// A word at the top of a screen.
pub fn text_button(id: &'static str, text: impl Into<SharedString>) -> Stateful<Div> {
    press(id)
        .h(px(48.))
        .px(px(12.))
        .flex()
        .items_center()
        .text_size(px(16.))
        .child(text.into())
}

/// An answer as wide as the screen.
pub fn wide_button(text: &'static str, color: u32) -> Stateful<Div> {
    press(text)
        .h(px(52.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(c(RAISED))
        .text_size(px(16.))
        .text_color(c(color))
        .child(text)
}

/// A round button with a sign on it, larger to a finger than to the eye.
pub fn round_button(id: &'static str, icon: &'static str) -> Stateful<Div> {
    press(id)
        .size(px(44.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(34.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(c(WELL))
                .child(sign(icon, 16., INK)),
        )
}

/// One of several things to choose from.
pub fn chip(id: impl Into<ElementId>, chosen: bool) -> Stateful<Div> {
    let (back, ink) = if chosen { (INK, BASE) } else { (RAISED, INK) };
    press(id)
        .h(px(40.))
        .px(px(15.))
        .flex()
        .items_center()
        .gap(px(9.))
        .rounded_full()
        .text_size(px(15.))
        .bg(c(back))
        .text_color(c(ink))
}

/// The room chips stand in.
pub fn chips() -> Div {
    div().flex().flex_wrap().gap(px(8.))
}
