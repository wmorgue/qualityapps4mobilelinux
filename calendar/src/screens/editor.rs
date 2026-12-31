//! The page an event is made or changed on, with its two dials.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, Entity, Focusable, SharedString, Window, div, prelude::*, px};

use super::{Act, Sheet};
use crate::app::Calendar;
use crate::components::buttons::{chip, chips, press, text_button};
use crate::components::dial::{DayMark, Dial, Grip, Scale, Turn};
use crate::components::field::Field;
use crate::components::form::{heading, mark, switch_line};
use crate::components::look::*;
use crate::components::panels::{self, from_below, shade};
use crate::data::dates::*;
use crate::data::recur::Freq;
use crate::data::store::{Draft, Occurrence, Repeat, Span};
use crate::device::feel::Click;
use crate::first_calendars;

/// The times the dial stops at, in minutes.
const STOP: f64 = 5.;

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Span,
    Discard,
}

#[derive(Clone, Copy, PartialEq)]
enum Which {
    Time,
    Date,
}

pub struct Editor {
    occurrence: Option<Occurrence>,
    draft: Draft,
    before: Draft,
    pub title: Entity<Field>,
    place: Entity<Field>,
    /// The dials turn the end, not the start.
    on_end: bool,
    /// Where the dials stand: minutes and days since 1970.
    time_at: f64,
    date_at: f64,
    turning: bool,
    grip: Grip,
    turned: Option<Instant>,
    ask: Option<Ask>,
    /// The field the cursor was in before the question.
    left: Option<Entity<Field>>,
}

impl Editor {
    fn active(&self) -> i64 {
        minutes(if self.on_end {
            self.draft.end
        } else {
            self.draft.start
        })
    }

    /// Moving the start takes the end along; the end never comes before it.
    fn set(&mut self, to: i64) {
        let start = minutes(self.draft.start);
        if self.on_end {
            self.draft.end = from_minutes(to.max(start));
        } else {
            let length = minutes(self.draft.end) - start;
            self.draft.start = from_minutes(to);
            self.draft.end = from_minutes(to + length);
        }
    }

    /// Turns a dial. Says what it clicked over, if anything changed.
    fn turn(&mut self, which: Which, turn: Turn) -> Option<Click> {
        let (time_at, date_at) = (self.time_at, self.date_at);
        let was = self.active();
        let by = match turn {
            Turn::By(by) | Turn::To(by) => by,
            Turn::Over => {
                self.turning = false;
                return None;
            }
        };
        self.turning = true;
        match which {
            Which::Time => {
                self.time_at += by;
                self.set(((self.time_at / STOP).round() * STOP) as i64);
                self.date_at = self.active().div_euclid(1440) as f64;
            }
            Which::Date => {
                self.date_at += by;
                self.set(self.date_at.round() as i64 * 1440 + was.rem_euclid(1440));
                self.time_at = self.active() as f64;
            }
        }
        if matches!(turn, Turn::To(_)) {
            // The dial runs there instead of jumping.
            (self.time_at, self.date_at) = (time_at, date_at);
        }
        let now = self.active();
        let over_hour = was.div_euclid(60) != now.div_euclid(60);
        match which {
            _ if now == was => None,
            Which::Time if !over_hour => Some(Click::Light),
            Which::Time => Some(Click::Firm),
            Which::Date => Some(Click::Day),
        }
    }

    fn rest(&self) -> (f64, f64) {
        (self.active() as f64, self.active().div_euclid(1440) as f64)
    }

    /// Lets the dials run to their stops. True while they move.
    pub(super) fn settle(&mut self, at_once: bool) -> bool {
        if self.turning {
            return false;
        }
        let (time, date) = self.rest();
        let near = (time - self.time_at).abs() < 0.2 && (date - self.date_at).abs() < 0.01;
        if near || at_once {
            (self.time_at, self.date_at) = (time, date);
            return false;
        }
        self.time_at += (time - self.time_at) * 0.3;
        self.date_at += (date - self.date_at) * 0.3;
        true
    }

    fn choose(&mut self, on_end: bool) {
        self.on_end = on_end;
        (self.time_at, self.date_at) = self.rest();
    }

    fn read(&self, cx: &gpui::App) -> Draft {
        let mut draft = self.draft.clone();
        draft.title = self.title.read(cx).text.trim().into();
        draft.place = self.place.read(cx).text.trim().into();
        draft
    }
}

impl Calendar {
    /// The editor on a new event at `start`, in minutes since 1970.
    pub fn edit_new(
        &mut self,
        start: i64,
        length: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.store.calendars.is_empty() {
            // Something else took them all away.
            let (name, color) = first_calendars(self.words)[0];
            let added = self.store.add_calendar(name, color);
            let failed = added.is_err();
            self.report(added);
            if failed {
                return cx.notify();
            }
        }
        let shown =
            (0..self.store.calendars.len()).find(|i| !self.hidden.contains(&self.folder(*i)));
        let draft = Draft {
            title: String::new(),
            place: String::new(),
            calendar: shown.unwrap_or(0),
            all_day: false,
            start: from_minutes(start),
            end: from_minutes(start + length),
            repeat: Repeat::Never,
        };
        self.edit(None, draft, window, cx);
    }

    pub(super) fn edit(
        &mut self,
        occurrence: Option<Occurrence>,
        draft: Draft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let words = self.words;
        let title = cx.new(|cx| {
            Field::new(
                &draft.title,
                words.pick("Название", "Title"),
                28.,
                window,
                cx,
            )
        });
        let place = cx.new(|cx| {
            Field::new(
                &draft.place,
                words.pick("Место", "Location"),
                17.,
                window,
                cx,
            )
        });
        if occurrence.is_none() {
            // The cursor waits in the title; the keyboard comes with a tap.
            window.focus(&title.focus_handle(cx), cx);
        }
        let mut editor = Editor {
            occurrence,
            before: draft.clone(),
            draft,
            title,
            place,
            on_end: false,
            time_at: 0.,
            date_at: 0.,
            turning: false,
            grip: Grip::default(),
            turned: None,
            ask: None,
            left: None,
        };
        editor.choose(false);
        self.feel.wake();
        self.open_sheet(Sheet::Edit(Box::new(editor)), cx);
    }

    /// Leaves the editor, or asks first when something would be lost.
    pub(super) fn editor_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sheet::Edit(editor)) = &mut self.sheet else {
            return;
        };
        if editor.ask.take().is_some() {
            // Back to where the cursor was, without the keyboard.
            if let Some(field) = editor.left.take() {
                window.focus(&field.focus_handle(cx), cx);
            }
            return cx.notify();
        }
        match editor.read(cx) == editor.before {
            true => self.close(window, cx),
            false => self.ask(Ask::Discard, window, cx),
        }
    }

    fn ask(&mut self, ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Sheet::Edit(editor)) = &mut self.sheet {
            editor.ask = Some(ask);
            let fields = [&editor.title, &editor.place].into_iter();
            let mut left = fields.filter(|field| field.focus_handle(cx).is_focused(window));
            editor.left = left.next().cloned();
            if let Some(field) = &editor.left {
                field.update(cx, |field, cx| field.rest(cx));
            }
        }
        self.hide_keyboard(window, cx);
    }

    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.sheet, Some(Sheet::Calendar(_))) {
            return self.calendar_done(window, cx);
        }
        let Some(Sheet::Edit(editor)) = &mut self.sheet else {
            return cx.propagate();
        };
        if editor.ask.is_some() {
            return;
        }
        let draft = editor.read(cx);
        match editor.occurrence.clone() {
            Some(_) if draft == editor.before => self.close(window, cx),
            Some(occurrence) if occurrence.repeats() => self.ask(Ask::Span, window, cx),
            occurrence => self.store_draft(occurrence, draft, Span::One, window, cx),
        }
    }

    /// Writes the draft down. The sheet stays when that fails, so nothing
    /// typed is lost.
    fn store_draft(
        &mut self,
        occurrence: Option<Occurrence>,
        draft: Draft,
        span: Span,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = match &occurrence {
            Some(occurrence) => self.store.change(occurrence, &draft, span),
            None => self.store.create(&draft),
        };
        if saved.is_ok() {
            self.go_to(day_number(draft.start.date()), cx);
            self.close(window, cx);
        } else if let Some(Sheet::Edit(editor)) = &mut self.sheet {
            editor.ask = None;
        }
        self.report(saved);
        cx.notify();
    }

    fn change(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Editor)) {
        if let Some(Sheet::Edit(editor)) = &mut self.sheet {
            change(editor);
            cx.notify();
        }
    }

    pub(super) fn editor_sheet(
        &self,
        editor: &Editor,
        clear: bool,
        keyboard: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let words = self.words;
        let draft = &editor.draft;
        let save = match editor.occurrence {
            None => words.pick("Добавить", "Add"),
            Some(_) => words.pick("Готово", "Done"),
        };
        let header = div()
            .flex_none()
            .pt(px(self.top + 6.))
            .px(px(12.))
            .flex()
            .justify_between()
            .child(
                text_button("cancel", words.pick("Отмена", "Cancel"))
                    .text_color(c(SOFT))
                    .on_click(cx.listener(|this, _, window, cx| this.sheet_back(window, cx))),
            )
            .child(
                text_button("save", save)
                    .font_weight(MEDIUM)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            );
        let readings = div()
            .flex()
            .child(self.reading(editor, false, cx))
            .child(self.reading(editor, true, cx));
        let hours = (!draft.all_day).then(|| self.dial(editor, Which::Time, cx).into_any_element());
        let days = self.dial(editor, Which::Date, cx).into_any_element();
        let all_day = switch_line(
            "all-day",
            None,
            words.pick("Весь день", "All day"),
            draft.all_day,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.change(cx, |editor| {
                editor.draft.all_day = !editor.draft.all_day;
                // An event that was all day has no hours yet.
                if !editor.draft.all_day && minutes(editor.draft.start) % 1440 == 0 {
                    let day = minutes(editor.draft.start);
                    editor.draft.start = from_minutes(day + 9 * 60);
                    editor.draft.end = from_minutes(day + 10 * 60);
                }
                editor.choose(editor.on_end);
            })
        }));
        let mut repeats = vec![
            Repeat::Never,
            Repeat::Every(Freq::Daily, 1),
            Repeat::Every(Freq::Weekly, 1),
            Repeat::Every(Freq::Weekly, 2),
            Repeat::Every(Freq::Monthly, 1),
            Repeat::Every(Freq::Yearly, 1),
        ];
        if !repeats.contains(&editor.before.repeat) {
            repeats.push(editor.before.repeat.clone());
        }
        let repeats = repeats.into_iter().enumerate().map(|(i, repeat)| {
            let text: SharedString = match &repeat {
                Repeat::Never => words.pick("Никогда", "Never").into(),
                Repeat::Every(freq, n) => words.every(*freq, *n).into(),
                Repeat::Other(_) => {
                    let rule = editor
                        .occurrence
                        .as_ref()
                        .and_then(|o| o.event.rule.as_ref());
                    rule.map(|rule| words.rule(rule)).unwrap_or_default().into()
                }
            };
            chip(("repeat", i), draft.repeat == repeat)
                .child(text)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(cx, |editor| editor.draft.repeat = repeat.clone())
                }))
        });
        let repeats: Vec<_> = repeats.collect();
        let calendars = self.store.calendars.iter().enumerate();
        let calendars = calendars.map(|(i, calendar)| {
            let name = self.calendar_name(i);
            chip(("in", i), draft.calendar == i)
                .child(mark(calendar.color))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(cx, |editor| editor.draft.calendar = i)
                }))
        });
        let calendars: Vec<_> = calendars.collect();
        let form = div()
            .id("form")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .child(
                div()
                    .px(px(24.))
                    .pt(px(14.))
                    .pb(px(48. + keyboard))
                    .child(
                        div()
                            .debug_selector(|| "title-field".into())
                            .child(editor.title.clone()),
                    )
                    .child(div().pt(px(12.)).child(editor.place.clone()))
                    .child(div().h(px(26.)))
                    .child(readings)
                    .children(hours)
                    .child(days)
                    .child(all_day)
                    .child(heading(words.pick("Календарь", "Calendar")))
                    .child(chips().children(calendars))
                    .child(heading(words.pick("Повтор", "Repeat")))
                    .child(chips().children(repeats)),
            );
        let ask = editor.ask.filter(|_| clear).map(|ask| {
            let (question, answers) = match ask {
                Ask::Span => {
                    let with = |span| -> Act {
                        let (o, d) = (editor.occurrence.clone(), editor.read(cx));
                        Rc::new(move |this, window, cx| {
                            this.store_draft(o.clone(), d.clone(), span, window, cx)
                        })
                    };
                    let one = words.pick("Только это", "This one only");
                    let following = words.pick("Это и следующие", "This and following");
                    let question = words.pick(
                        "Событие повторяется. Что изменить?",
                        "This event repeats. What should change?",
                    );
                    let mut answers = vec![(one, INK, with(Span::One))];
                    answers.push((following, INK, with(Span::Following)));
                    (question, answers)
                }
                Ask::Discard => {
                    let discard: Act = Rc::new(|this, window, cx| this.close(window, cx));
                    let text = words.pick("Не сохранять", "Discard changes");
                    let question =
                        words.pick("Изменения не сохранены.", "The changes are not saved.");
                    (question, vec![(text, DANGER, discard)])
                }
            };
            let stay: Act = Rc::new(|this, window, cx| this.sheet_back(window, cx));
            let mut answers = answers;
            answers.push((words.pick("Продолжить", "Keep editing"), SOFT, stay));
            let sheet = from_below(keyboard).bottom(px(0.));
            let sheet = sheet.child(panels::question(question, None));
            let sheet = sheet.child(self.choices(answers, cx));
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full()
                .child(shade(1.))
                .child(sheet)
        });
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(form)
            .children(ask)
            .into_any_element()
    }

    /// The start or the end in large figures; a tap gives it the dials.
    fn reading(&self, editor: &Editor, end: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let words = self.words;
        let chosen = editor.on_end == end;
        let at = if end {
            editor.draft.end
        } else {
            editor.draft.start
        };
        let day = words.short_date(at.date());
        let (big, small) = match editor.draft.all_day {
            true => (
                format!("{:02} {}", at.day(), words.month_short(at.date())),
                words.day_name(weekday(at.date())).to_string(),
            ),
            false => (words.time(at), day),
        };
        let name = match end {
            true => words.pick("Конец", "End"),
            false => words.pick("Начало", "Start"),
        };
        press(if end { "end" } else { "start" })
            .flex_1()
            .text_size(px(13.))
            .text_color(c(if chosen { INK } else { SOFT }))
            .child(name)
            .child(
                div()
                    .text_size(px(if words.twelve { 34. } else { 40. }))
                    .line_height(px(50.))
                    .font_weight(LIGHT)
                    .font_features(large_features())
                    .child(big),
            )
            .child(small)
            .on_click(
                cx.listener(move |this, _, _, cx| this.change(cx, |editor| editor.choose(end))),
            )
    }

    fn dial(&self, editor: &Editor, which: Which, cx: &mut Context<Self>) -> Dial {
        let words = self.words;
        let today = self.today() as i64;
        let (id, at, scale) = match which {
            Which::Time => {
                let twelve = words.twelve;
                ("time-dial", editor.time_at, Scale::Hours { twelve })
            }
            Which::Date => {
                let day = move |n: i64| {
                    let d = from_number(n as i32);
                    let name = match d.day() {
                        1 => words.month_short(d),
                        _ => words.day_short(weekday(d)).to_lowercase(),
                    };
                    DayMark {
                        number: format!("{:02}", d.day()).into(),
                        name: name.into(),
                        strong: n == today,
                    }
                };
                ("date-dial", editor.date_at, Scale::Days(Rc::new(day)))
            }
        };
        let view = cx.entity();
        Dial {
            id,
            scale,
            at,
            // What is being set speaks in the colour of its calendar.
            color: self.store.calendars[editor.draft.calendar].color,
            covered: editor.ask.is_some(),
            grip: editor.grip.clone(),
            on_turn: Rc::new(move |turn, _, cx| {
                view.update(cx, |this, cx| this.dial_turned(which, turn, cx))
            }),
        }
    }

    fn dial_turned(&mut self, which: Which, turn: Turn, cx: &mut Context<Self>) {
        let now = Instant::now();
        let mut click = None;
        self.change(cx, |editor| {
            click = editor.turn(which, turn);
            editor.turned = Some(now);
        });
        if let Some(click) = click {
            self.feel.click(click);
        }
        if turn == Turn::Over {
            return;
        }
        // A wheel does not say when it stops.
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(140))
                .await;
            this.update(cx, |this, cx| {
                this.change(cx, |editor| {
                    if editor.turned == Some(now) && !editor.grip.held() {
                        editor.turning = false;
                    }
                })
            })
            .ok();
        })
        .detach();
    }
}
