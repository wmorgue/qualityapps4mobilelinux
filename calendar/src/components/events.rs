//! What the list of a day is made of.

use gpui::{App, Div, SharedString, Window, div, prelude::*, px};

use super::look::*;

/// The name of a part of the day and the hours it takes.
#[derive(IntoElement)]
pub struct PartName {
    pub name: SharedString,
    pub hours: SharedString,
}

impl RenderOnce for PartName {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .h(px(42.))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(MEDIUM)
                    .child(self.name),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(c(SOFT))
                    .child(self.hours),
            )
    }
}

/// An event in the list of a day.
#[derive(IntoElement)]
pub struct EventLine {
    pub title: SharedString,
    pub time: SharedString,
    pub past: bool,
}

impl RenderOnce for EventLine {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .h(px(34.))
            .flex()
            .items_center()
            .gap(px(12.))
            .text_color(c(if self.past { SOFT } else { INK }))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(px(16.))
                    .font_weight(LIGHT)
                    .child(self.title),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(13.))
                    .font_weight(LIGHT)
                    .child(self.time),
            )
    }
}

/// Events of one calendar in a row, held together by a bar in its colour.
pub fn held_together(color: u32, lines: impl IntoIterator<Item = impl IntoElement>) -> Div {
    let bar = div()
        .absolute()
        .left(px(0.))
        .top(px(6.))
        .bottom(px(6.))
        .w(px(4.))
        .rounded(px(2.))
        .bg(c(color));
    div()
        .relative()
        .mb(px(7.))
        .pl(px(14.))
        .child(bar)
        .children(lines)
}
