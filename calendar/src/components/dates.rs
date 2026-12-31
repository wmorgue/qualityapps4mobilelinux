//! A date, on the strip and in the month.

use gpui::{App, Div, SharedString, Window, div, prelude::*, px};

use super::look::*;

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
