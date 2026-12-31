//! The pieces the screens are put together from. Each is plain data that
//! draws itself and knows nothing of the calendar behind it.

use gpui::{App, Div, SharedString, Window, div, prelude::*, px};

use crate::look::*;

/// A date on the strip.
#[derive(IntoElement)]
pub struct DayPill {
    pub number: SharedString,
    pub month: SharedString,
    pub chosen: bool,
    pub today: bool,
    pub dots: Vec<u32>,
}

impl RenderOnce for DayPill {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let strong = self.chosen || self.today;
        div()
            .size_full()
            .pt(px(15.))
            .flex()
            .flex_col()
            .items_center()
            .rounded(px(26.))
            .bg(c(if self.chosen { WELL } else { BASE }))
            .text_size(px(16.))
            .line_height(px(20.))
            .text_color(c(if self.chosen { INK } else { SOFT }))
            .child(
                div()
                    .font_weight(MEDIUM)
                    .text_color(c(if strong { INK } else { SOFT }))
                    .child(self.number),
            )
            .child(self.month)
            .child(dots(self.dots, self.chosen).pt(px(5.)))
    }
}

/// A date in the month.
#[derive(IntoElement)]
pub struct MonthCell {
    pub number: SharedString,
    pub chosen: bool,
    pub today: bool,
    pub weekend: bool,
    pub dots: Vec<u32>,
}

impl RenderOnce for MonthCell {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let ink = match (self.chosen, self.weekend && !self.today) {
            (true, _) => BASE,
            (_, true) => SOFT,
            _ => INK,
        };
        let number = div()
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(self.chosen, |d| d.bg(c(INK)))
            .when(self.today && !self.chosen, |d| {
                d.border_1().border_color(c(SOFT))
            })
            .text_color(c(ink))
            .child(self.number);
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .text_size(px(16.))
            .child(number)
            .child(dots(self.dots, true).pt(px(3.)))
    }
}

/// The calendars a day has something in.
fn dots(colors: Vec<u32>, bright: bool) -> Div {
    let dot = |color| div().size(px(4.)).rounded_full().bg(c(color));
    div()
        .flex()
        .gap(px(3.))
        .opacity(if bright { 1. } else { 0.5 })
        .children(colors.into_iter().take(4).map(dot))
}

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
