//! The dates above the sheet: a strip of days, and behind it the month and
//! the year.

use gpui::{AnyElement, Context, Div, div, prelude::*, px};

use super::Sheet;
use crate::app::Calendar;
use crate::app::motion::PITCH;
use crate::components::buttons::press;
use crate::components::dates::{DayPill, MonthCell};
use crate::components::look::*;
use crate::data::dates::*;

const PILL: f32 = 52.;
const SIDE: f32 = 14.;
const WEEK: f32 = 44.;

impl Calendar {
    /// The colours of the calendars that day `n` has something in.
    fn colors(&self, n: i32) -> Vec<u32> {
        let mut colors = vec![];
        for o in self.on_day(n) {
            let color = self.store.calendars[o.event.calendar].color;
            if !colors.contains(&color) {
                colors.push(color);
            }
        }
        colors
    }

    pub fn strip_view(&self, width: f32, cx: &mut Context<Self>) -> Div {
        // The strip goes along when the day is swiped.
        let lean = self.strip.lean() + self.page.lean();
        let middle = self.day as f32 + lean;
        let half = (width / 2. / PITCH) as i32 + 1;
        let first = middle.round() as i32 - half;
        let pills = (first..=first + 2 * half).map(|n| {
            let date = from_number(n);
            let from_middle = (n - self.day) as f32 - lean;
            let pill = DayPill {
                number: format!("{:02}", date.day()).into(),
                month: self.words.month_short(date).into(),
                chosen: n == self.day,
                today: n == self.today(),
                dots: self.colors(n),
            };
            press(("strip", n as u64))
                .absolute()
                .top(px(12.))
                .left(px(width / 2. + from_middle * PITCH - PILL / 2.))
                .w(px(PILL))
                .h(px(76.))
                .child(pill)
                .on_click(cx.listener(move |this, _, _, cx| this.go_to(n, cx)))
        });
        div().absolute().size_full().children(pills)
    }

    pub fn grid_view(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let words = self.words;
        let (year, month) = (self.month.div_euclid(12), self.month.rem_euclid(12));
        let title = match self.years {
            true => year.to_string(),
            false => format!("{} {year}", words.month(month)),
        };
        let lean = self.grid.lean();
        let pages: &[i32] = if lean == 0. { &[0] } else { &[-1, 0, 1] };
        let pages = pages.iter().map(|page| {
            let content = match self.years {
                true => self.year_page(year + page, cx),
                false => self.month_page(self.month + page, cx),
            };
            div()
                .absolute()
                .top(px(0.))
                .left(px((*page as f32 - lean) * width))
                .w(px(width))
                .px(px(SIDE))
                .child(content)
        });
        let pages: Vec<_> = pages.collect();
        let row = div()
            .h(px(46.))
            .pl(px(SIDE + 10.))
            .pr(px(SIDE))
            .flex()
            .items_center()
            .justify_between()
            .child(
                press("year")
                    .py(px(10.))
                    .text_size(px(20.))
                    .font_weight(MEDIUM)
                    .child(title)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.years = !this.years;
                        cx.notify();
                    })),
            )
            .child(
                press("settings")
                    .p(px(10.))
                    .text_size(px(14.))
                    .text_color(c(SOFT))
                    .child(words.pick("Настройки", "Settings"))
                    .on_click(cx.listener(|this, _, _, cx| this.open_sheet(Sheet::Settings, cx))),
            );
        div()
            .absolute()
            .size_full()
            .flex()
            .flex_col()
            .child(row)
            .child(div().relative().flex_1().children(pages))
    }

    fn month_page(&self, month: i32, cx: &mut Context<Self>) -> AnyElement {
        let words = self.words;
        let first = day_number(month_start(month));
        let lead = (weekday(from_number(first)) - words.week_start).rem_euclid(7);
        let names = (0..7).map(|i| {
            div()
                .flex_1()
                .text_center()
                .child(words.day_short((words.week_start + i) % 7))
        });
        let weeks = (0..6).map(|week| {
            let days = (0..7).map(|i| {
                let n = first + week * 7 + i - lead;
                let cell = div().flex_1();
                if n < first || n >= first + month_length(month) {
                    return cell.into_any_element();
                }
                let date = MonthCell {
                    number: from_number(n).day().to_string().into(),
                    chosen: n == self.day,
                    today: n == self.today(),
                    weekend: weekday(from_number(n)) > 4,
                    dots: self.colors(n),
                };
                press(("day", n as u64))
                    .flex_1()
                    .child(date)
                    .on_click(cx.listener(move |this, _, _, cx| this.go_to(n, cx)))
                    .into_any_element()
            });
            div().h(px(WEEK)).flex().children(days.collect::<Vec<_>>())
        });
        div()
            .child(
                div()
                    .h(px(26.))
                    .flex()
                    .text_size(px(12.))
                    .text_color(c(SOFT))
                    .children(names),
            )
            .children(weeks.collect::<Vec<_>>())
            .into_any_element()
    }

    fn year_page(&self, year: i32, cx: &mut Context<Self>) -> AnyElement {
        let rows = (0..4).map(|row| {
            let months = (0..3).map(|i| {
                let month = year * 12 + row * 3 + i;
                let chosen = month == month_number(from_number(self.day));
                let current = month == month_number(self.now.date());
                press(("month", month as u64))
                    .flex_1()
                    .h(px(48.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .when(chosen, |d| d.bg(c(INK)).text_color(c(BASE)))
                    .when(current && !chosen, |d| d.border_1().border_color(c(SOFT)))
                    .child(self.words.month(row * 3 + i))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        (this.month, this.years) = (month, false);
                        cx.notify();
                    }))
            });
            div()
                .flex()
                .gap(px(6.))
                .children(months.collect::<Vec<_>>())
        });
        div()
            .pt(px(10.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .text_size(px(16.))
            .children(rows.collect::<Vec<_>>())
            .into_any_element()
    }
}
