//! The day on its sheet: morning, afternoon and night.

use gpui::{AnyElement, Context, Div, SharedString, div, prelude::*, px};

use crate::app::{Calendar, New, Today};
use crate::dates::*;
use crate::look::*;
use crate::motion::Zone;
use crate::parts::{EventLine, PartName, held_together};
use crate::store::Occurrence;

const SIDE: f32 = 24.;

/// The hour each part of the day begins at, where the next one does, and
/// when a new event in it starts if nothing says otherwise.
pub const PARTS: [(i64, i64, i64); 3] = [(0, 12, 9), (12, 18, 13), (18, 24, 19)];

/// Events that follow each other in one calendar.
pub struct Group {
    pub calendar: usize,
    pub events: Vec<Occurrence>,
}

#[derive(Default)]
pub struct Plan {
    pub all_day: Vec<Group>,
    pub parts: [Vec<Group>; 3],
}

impl Calendar {
    /// The minutes of day `n` that `o` takes.
    fn minutes_on(o: &Occurrence, n: i32) -> (i64, i64) {
        let midnight = n as i64 * 1440;
        let (start, end) = (minutes(o.start) - midnight, minutes(o.end) - midnight);
        (start.max(0), end.min(1440))
    }

    pub fn plan(&self, n: i32) -> Plan {
        let mut plan = Plan::default();
        for o in self.on_day(n) {
            let (start, end) = Self::minutes_on(&o, n);
            let groups = if o.all_day() || (start, end) == (0, 1440) {
                &mut plan.all_day
            } else {
                let part = PARTS.iter().rposition(|part| start >= part.0 * 60);
                &mut plan.parts[part.unwrap_or(0)]
            };
            let calendar = o.event.calendar;
            match groups.last_mut().filter(|g| g.calendar == calendar) {
                Some(group) => group.events.push(o),
                None => groups.push(Group {
                    calendar,
                    events: vec![o],
                }),
            }
        }
        plan
    }

    pub fn title(&self, o: &Occurrence) -> SharedString {
        match o.event.title.trim() {
            "" => self.words.pick("Без названия", "Untitled").into(),
            title => title.to_string().into(),
        }
    }

    pub fn day_view(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let lean = self.page.lean();
        let pages: &[i32] = if lean == 0. { &[0] } else { &[-1, 0, 1] };
        let pages: Vec<_> = pages
            .iter()
            .map(|page| {
                div()
                    .absolute()
                    .top(px(0.))
                    .left(px((*page as f32 - lean) * width))
                    .w(px(width))
                    .h_full()
                    .child(self.day_page(self.day + page, *page == 0, width, cx))
            })
            .collect();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.day_title(width, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_hidden()
                    .children(pages),
            )
    }

    /// The sheet's handle, the day's name, and what makes an event.
    fn day_title(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let words = self.words;
        let handle = Self::press("handle")
            .h(px(30.))
            .pt(px(11.))
            .flex()
            .justify_center()
            .child(div().w(px(32.)).h(px(3.)).rounded_full().bg(c(SOFT)))
            .on_click(cx.listener(|this, _, _, cx| this.set_wide(!this.wide, cx)));
        let today = (self.day != self.today()).then(|| {
            Self::press("today")
                .h(px(44.))
                .px(px(12.))
                .flex()
                .items_center()
                .text_size(px(14.))
                .text_color(c(SOFT))
                .child(words.pick("Сегодня", "Today"))
                .on_click(cx.listener(|this, _, window, cx| this.go_today(&Today, window, cx)))
        });
        let add = Self::press("add")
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
                    .child(Self::icon("plus.svg")),
            )
            .on_click(cx.listener(|this, _, window, cx| this.new_event(&New, window, cx)));
        div()
            .id("title")
            .flex_none()
            .on_scroll(
                cx.listener(move |this, event, _, cx| this.panned(Zone::Title, event, width, cx)),
            )
            .child(handle)
            .child(
                div()
                    .h(px(64.))
                    .pl(px(SIDE))
                    .pr(px(SIDE - 5.))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(33.))
                            .child(words.near_day(self.day, self.today())),
                    )
                    .children(today)
                    .child(add),
            )
    }

    fn day_page(&self, n: i32, here: bool, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let words = self.words;
        let plan = self.plan(n);
        let mut list = div().px(px(SIDE)).pb(px(48.));
        let mut count = 0;
        if !plan.all_day.is_empty() {
            list = list.child(div().pt(px(6.)).children(self.lines(
                plan.all_day,
                n,
                &mut count,
                cx,
            )));
        }
        for (i, groups) in plan.parts.into_iter().enumerate() {
            let (from, to, _) = PARTS[i];
            let name = PartName {
                name: words.part(i).into(),
                hours: words.hours(from, to).into(),
            };
            let free = groups.is_empty().then(|| {
                div()
                    .h(px(36.))
                    .flex()
                    .items_center()
                    .text_size(px(16.))
                    .font_weight(LIGHT)
                    .text_color(c(SOFT))
                    .child(words.pick("Свободно", "Free"))
            });
            // The name, and the empty room under it, make an event there.
            let head = Self::press(("part", i))
                .child(name)
                .children(free)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let start = this.free_hour(i) * 60 + n as i64 * 1440;
                    this.edit_new(start, 60, window, cx)
                }));
            let lines = self.lines(groups, n, &mut count, cx);
            list = list.child(div().pt(px(14.)).child(head).children(lines));
        }
        let scroll = div().id(("page", n as u64)).size_full();
        let scroll = match here {
            // While the sheet is pulled its list stays where it is.
            true if self.pan.pulls() => scroll.overflow_hidden(),
            true => scroll
                .overflow_y_scroll()
                .track_scroll(&self.events_scroll()),
            false => scroll.overflow_hidden(),
        };
        scroll
            .restrict_scroll_to_axis()
            .on_scroll(
                cx.listener(move |this, event, _, cx| this.panned(Zone::Events, event, width, cx)),
            )
            .child(list)
            .into_any_element()
    }

    /// The hour a new event in part `i` of the open day begins at: the next
    /// one if that part is going on now.
    fn free_hour(&self, i: usize) -> i64 {
        let (from, to, usual) = PARTS[i];
        let next = self.now.hour() as i64 + 1;
        let going_on = self.day == self.today() && (from + 1..to).contains(&next);
        if going_on { next } else { usual }
    }

    fn lines(
        &self,
        groups: Vec<Group>,
        n: i32,
        count: &mut usize,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let mut all = vec![];
        for group in groups {
            let color = self.store.calendars[group.calendar].color;
            let mut lines = vec![];
            for o in group.events {
                let line = EventLine {
                    title: self.title(&o),
                    time: self.when(&o, n).into(),
                    past: !o.all_day() && o.end <= self.now,
                };
                lines.push(
                    Self::press(("event", *count)).child(line).on_click(
                        cx.listener(move |this, _, _, cx| this.open_event(o.clone(), cx)),
                    ),
                );
                *count += 1;
            }
            all.push(held_together(color, lines));
        }
        all
    }

    /// What stands beside `o` in the list of day `n`.
    fn when(&self, o: &Occurrence, n: i32) -> String {
        let words = self.words;
        let midnight = n as i64 * 1440;
        match Self::minutes_on(o, n) {
            _ if o.all_day() => words.pick("весь день", "all day").into(),
            (0, 1440) => words.pick("весь день", "all day").into(),
            (0, _) if minutes(o.start) < midnight => {
                format!("{} {}", words.pick("до", "until"), words.time(o.end))
            }
            _ => words.time(o.start),
        }
    }
}
