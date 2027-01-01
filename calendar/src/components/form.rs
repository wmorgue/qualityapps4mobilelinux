//! The lines of a form or a page of settings.

use gpui::{App, Div, ElementId, SharedString, Stateful, Window, div, prelude::*, px};

use super::buttons::{press, sign};
use super::look::*;

/// The small name over a group of lines.
pub fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .pt(px(20.))
        .pb(px(10.))
        .text_size(px(13.))
        .text_color(c(SOFT))
        .child(text.into())
}

/// The bar of a calendar, as it stands beside its events.
pub fn mark(color: u32) -> Div {
    div()
        .flex_none()
        .w(px(4.))
        .h(px(16.))
        .rounded(px(2.))
        .bg(c(color))
}

/// A line with a switch at its end; the whole line turns it.
pub fn switch_line(
    id: impl Into<ElementId>,
    color: Option<u32>,
    text: impl Into<SharedString>,
    on: bool,
) -> Stateful<Div> {
    press(id)
        .h(px(54.))
        .flex()
        .items_center()
        .gap(px(12.))
        .text_size(px(16.))
        .children(color.map(mark))
        .child(div().flex_1().min_w(px(0.)).truncate().child(text.into()))
        .child(Lever { on })
}

/// A line that says what is chosen and leads to the menu of the rest.
pub fn menu_line(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    value: impl Into<SharedString>,
) -> Stateful<Div> {
    press(id)
        .h(px(54.))
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(px(16.))
        .child(div().flex_none().pr(px(12.)).child(text.into()))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_right()
                .text_color(c(SOFT))
                .child(value.into()),
        )
        .child(sign("updown.svg", 14., SOFT))
}

/// One line of a menu, with a tick if it is the one.
pub fn choice_line(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    chosen: bool,
) -> Stateful<Div> {
    press(id)
        .h(px(50.))
        .flex()
        .items_center()
        .gap(px(12.))
        .text_size(px(16.))
        .child(div().flex_1().min_w(px(0.)).truncate().child(text.into()))
        .children(chosen.then(|| sign("check.svg", 18., INK)))
}

/// A switch.
#[derive(IntoElement)]
pub struct Lever {
    pub on: bool,
}

impl RenderOnce for Lever {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (back, knob) = if self.on { (INK, BASE) } else { (RAISED, SOFT) };
        div()
            .flex_none()
            .w(px(46.))
            .h(px(28.))
            .p(px(4.))
            .flex()
            .when(self.on, |d| d.justify_end())
            .rounded_full()
            .bg(c(back))
            .child(div().size(px(20.)).rounded_full().bg(c(knob)))
    }
}
