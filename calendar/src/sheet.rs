//! What comes up over the calendar: an event, the editor with its two dials,
//! the list of calendars.

use std::fs;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, DispatchPhase, Div, Entity, Focusable, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, ScrollEvent, SharedString, TouchPhase, Window, canvas,
    div, prelude::*, px,
};

use crate::app::Calendar;
use crate::dates::*;
use crate::field::Field;
use crate::look::*;
use crate::parts::Lever;
use crate::recur::Freq;
use crate::store::{Draft, Occurrence, Repeat, Span, default_root};

/// Points on the dials: a minute and a day.
const MINUTE: f32 = 1.9;
const DAY: f32 = 52.;
/// The times the dial stops at, in minutes.
const STOP: f64 = 5.;
const RISE: f32 = 0.28;

pub enum Sheet {
    Event {
        occurrence: Occurrence,
        deleting: bool,
    },
    Edit(Box<Editor>),
    Calendars,
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Span,
    Discard,
}

#[derive(Clone, Copy, PartialEq)]
enum Dial {
    Time,
    Date,
}

pub struct Editor {
    occurrence: Option<Occurrence>,
    draft: Draft,
    before: Draft,
    title: Entity<Field>,
    place: Entity<Field>,
    /// The dials turn the end, not the start.
    on_end: bool,
    /// Where the dials stand: minutes and days since 1970.
    time_at: f64,
    date_at: f64,
    turning: Option<Dial>,
    /// The dial under the mouse, where it was taken and where it stood.
    grab: Option<(Dial, f32, f64, bool)>,
    turned: Option<Instant>,
    ask: Option<Ask>,
}

type Act = Rc<dyn Fn(&mut Calendar, &mut Window, &mut Context<Calendar>)>;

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

    fn turn(&mut self, dial: Dial, by: f64) {
        self.turning = Some(dial);
        let active = self.active();
        match dial {
            Dial::Time => {
                self.time_at += by;
                self.set(((self.time_at / STOP).round() * STOP) as i64);
                self.date_at = self.active().div_euclid(1440) as f64;
            }
            Dial::Date => {
                self.date_at += by;
                self.set(self.date_at.round() as i64 * 1440 + active.rem_euclid(1440));
                self.time_at = self.active() as f64;
            }
        }
    }

    fn rest(&self) -> (f64, f64) {
        (self.active() as f64, self.active().div_euclid(1440) as f64)
    }

    /// Lets the dials run to their stops. True while they move.
    fn settle(&mut self, at_once: bool) -> bool {
        if self.turning.is_some() {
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
    pub fn open_sheet(&mut self, sheet: Sheet, cx: &mut Context<Self>) {
        self.risen = (!self.still).then(Instant::now);
        self.sheet = Some(sheet);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sheet = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub fn open_event(&mut self, occurrence: Occurrence, cx: &mut Context<Self>) {
        self.open_sheet(
            Sheet::Event {
                occurrence,
                deleting: false,
            },
            cx,
        );
    }

    /// The editor on a new event at `start`, in minutes since 1970.
    pub fn edit_new(
        &mut self,
        start: i64,
        length: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

    fn edit(
        &mut self,
        occurrence: Option<Occurrence>,
        draft: Draft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let words = self.words;
        let title = cx.new(|cx| Field::new(&draft.title, words.pick("Название", "Title"), 28., cx));
        let place = cx.new(|cx| Field::new(&draft.place, words.pick("Место", "Location"), 17., cx));
        if occurrence.is_none() {
            window.focus(&title.focus_handle(cx), cx);
            window.request_virtual_keyboard();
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
            turning: None,
            grab: None,
            turned: None,
            ask: None,
        };
        editor.choose(false);
        self.open_sheet(Sheet::Edit(Box::new(editor)), cx);
    }

    pub fn sheet_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &mut self.sheet {
            Some(Sheet::Edit(editor)) => {
                if editor.ask.take().is_none() {
                    if editor.read(cx) == editor.before {
                        return self.close(window, cx);
                    }
                    editor.ask = Some(Ask::Discard);
                }
                cx.notify();
            }
            Some(Sheet::Event { deleting, .. }) if *deleting => {
                *deleting = false;
                cx.notify();
            }
            _ => self.close(window, cx),
        }
    }

    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sheet::Edit(editor)) = &mut self.sheet else {
            return cx.propagate();
        };
        if editor.ask.is_some() {
            return;
        }
        let draft = editor.read(cx);
        match editor.occurrence.clone() {
            Some(_) if draft == editor.before => self.close(window, cx),
            Some(occurrence) if occurrence.repeats() => {
                editor.ask = Some(Ask::Span);
                cx.notify();
            }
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

    fn delete(
        &mut self,
        occurrence: &Occurrence,
        span: Span,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let deleted = self.store.remove(occurrence, span);
        self.report(deleted);
        self.close(window, cx);
    }

    fn change(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Editor)) {
        if let Some(Sheet::Edit(editor)) = &mut self.sheet {
            change(editor);
            cx.notify();
        }
    }

    pub fn sheet_layer(
        &mut self,
        keyboard: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let come = match self.risen {
            Some(since) => {
                let t = (since.elapsed().as_secs_f32() / RISE).min(1.);
                if t < 1. {
                    window.request_animation_frame();
                } else {
                    self.risen = None;
                }
                1. - (1. - t).powi(3)
            }
            None => 1.,
        };
        let still = self.still;
        if let Some(Sheet::Edit(editor)) = &mut self.sheet
            && editor.settle(still)
        {
            window.request_animation_frame();
        }
        let (full, content) = match self.sheet.as_ref()? {
            Sheet::Event {
                occurrence,
                deleting,
            } => (false, self.event_sheet(occurrence, *deleting, cx)),
            Sheet::Calendars => (false, self.calendars_sheet(cx)),
            Sheet::Edit(editor) => (true, self.editor_sheet(editor, keyboard, cx)),
        };
        let height = f32::from(window.viewport_size().height);
        let down = px((1. - come) * if full { height } else { 320. });
        let dim = shade(come).on_click(cx.listener(move |this, _, window, cx| {
            if !full {
                this.close(window, cx);
            }
        }));
        let sheet = match full {
            true => div()
                .absolute()
                .left(px(0.))
                .top(down)
                .w_full()
                .h(px(height))
                .bg(c(SHEET))
                .occlude()
                .child(content),
            false => from_below(0.).bottom(-down).child(content),
        };
        Some(
            div()
                .absolute()
                .size_full()
                .child(dim)
                .child(sheet)
                .into_any_element(),
        )
    }

    fn event_sheet(&self, o: &Occurrence, deleting: bool, cx: &mut Context<Self>) -> AnyElement {
        let words = self.words;
        let draft = Draft::of(o);
        let (from, to) = (draft.start, draft.end);
        let one_day = from.date() == to.date();
        let when = match (o.all_day(), one_day) {
            (true, true) => words.pick("Весь день", "All day").into(),
            (true, false) => format!(
                "{} – {}",
                words.short_date(from.date()),
                words.short_date(to.date())
            ),
            (false, true) => format!("{} – {}", words.time(from), words.time(to)),
            (false, false) => format!(
                "{}, {} – {}, {}",
                words.short_date(from.date()),
                words.time(from),
                words.short_date(to.date()),
                words.time(to)
            ),
        };
        let line = |text: String| div().text_color(c(SOFT)).child(text);
        let calendar = &self.store.calendars[o.event.calendar];
        let about = div()
            .px(px(24.))
            .pt(px(28.))
            .pb(px(24.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .text_size(px(15.))
            .child(
                div()
                    .text_size(px(28.))
                    .line_height(px(34.))
                    .child(self.title(o)),
            )
            .child(div().pt(px(8.)).text_size(px(17.)).child(when))
            .child(line(words.long_date(from.date())))
            .children(o.event.rule.as_ref().map(|rule| line(words.rule(rule))))
            .children((!o.event.place.is_empty()).then(|| line(o.event.place.clone())))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(mark(calendar.color))
                    .child(line(calendar.name.clone())),
            )
            .children((!o.event.notes.is_empty()).then(|| {
                div()
                    .id("notes")
                    .mt(px(8.))
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .child(o.event.notes.clone())
            }));
        let buttons = if deleting {
            let act = |span| -> Act {
                let o = o.clone();
                Rc::new(move |this, window, cx| this.delete(&o, span, window, cx))
            };
            let mut all = vec![];
            if o.repeats() {
                let one = words.pick("Удалить только это", "Delete this one");
                all.push((one, DANGER, act(Span::One)));
                if o.event.rule.is_some() {
                    let text = words.pick("Удалить это и следующие", "Delete this and following");
                    all.push((text, DANGER, act(Span::Following)));
                }
            } else {
                let text = words.pick("Удалить событие", "Delete event");
                all.push((text, DANGER, act(Span::One)));
            }
            let keep: Act = Rc::new(|this, window, cx| this.sheet_back(window, cx));
            all.push((words.pick("Оставить", "Keep"), INK, keep));
            self.choices(all, cx)
        } else {
            let edited = o.clone();
            let edit: Act = Rc::new(move |this, window, cx| {
                this.edit(Some(edited.clone()), draft.clone(), window, cx)
            });
            let delete: Act = Rc::new(|this, _, cx| {
                if let Some(Sheet::Event { deleting, .. }) = &mut this.sheet {
                    *deleting = true;
                    cx.notify();
                }
            });
            self.choices(
                vec![
                    (words.pick("Изменить", "Edit"), INK, edit),
                    (words.pick("Удалить", "Delete"), DANGER, delete),
                ],
                cx,
            )
        };
        div().child(about).child(buttons).into_any_element()
    }

    /// A column of wide buttons.
    fn choices(&self, all: Vec<(&'static str, u32, Act)>, cx: &mut Context<Self>) -> Div {
        let buttons = all.into_iter().map(|(text, color, act)| {
            Self::press(text)
                .h(px(52.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(c(RAISED))
                .text_size(px(16.))
                .text_color(c(color))
                .child(text)
                .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx)))
        });
        div()
            .px(px(16.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(buttons)
    }

    fn calendars_sheet(&self, cx: &mut Context<Self>) -> AnyElement {
        let calendars = self.store.calendars.iter().enumerate();
        let rows = calendars.map(|(i, calendar)| {
            let shown = !self.hidden.contains(&self.folder(i));
            Self::press(("calendar", i))
                .h(px(54.))
                .flex()
                .items_center()
                .gap(px(12.))
                .text_size(px(17.))
                .font_weight(LIGHT)
                .child(mark(calendar.color))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .child(calendar.name.clone()),
                )
                .child(Lever { on: shown })
                .on_click(cx.listener(move |this, _, _, cx| {
                    let folder = this.folder(i);
                    if !this.hidden.remove(&folder) {
                        this.hidden.insert(folder);
                    }
                    let names: Vec<_> = this.hidden.iter().map(String::as_str).collect();
                    let file = default_root().join(".notboring-hidden");
                    let saved = fs::write(file, names.join("\n"));
                    this.report(saved);
                    cx.notify();
                }))
        });
        let title = self.words.pick("Календари", "Calendars");
        div()
            .px(px(24.))
            .pt(px(28.))
            .child(div().pb(px(12.)).text_size(px(28.)).child(title))
            .children(rows)
            .into_any_element()
    }

    fn editor_sheet(&self, editor: &Editor, keyboard: f32, cx: &mut Context<Self>) -> AnyElement {
        let words = self.words;
        let draft = &editor.draft;
        let button = |id: &'static str, text: &'static str| {
            Self::press(id)
                .h(px(48.))
                .px(px(12.))
                .flex()
                .items_center()
                .text_size(px(16.))
                .child(text)
        };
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
                button("cancel", words.pick("Отмена", "Cancel"))
                    .text_color(c(SOFT))
                    .on_click(cx.listener(|this, _, window, cx| this.sheet_back(window, cx))),
            )
            .child(
                button("save", save)
                    .font_weight(MEDIUM)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            );
        let readings = div()
            .flex()
            .child(self.reading(editor, false, cx))
            .child(self.reading(editor, true, cx));
        let hours = (!draft.all_day).then(|| self.dial(editor, Dial::Time, cx).into_any_element());
        let days = self.dial(editor, Dial::Date, cx).into_any_element();
        let all_day = Self::press("all-day")
            .h(px(56.))
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(16.))
            .child(words.pick("Весь день", "All day"))
            .child(Lever { on: draft.all_day })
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
            chip(("repeat", i).into(), draft.repeat == repeat)
                .child(text)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(cx, |editor| editor.draft.repeat = repeat.clone())
                }))
        });
        let repeats: Vec<_> = repeats.collect();
        let calendars = self.store.calendars.iter().enumerate();
        let calendars = calendars.map(|(i, calendar)| {
            chip(("in", i).into(), draft.calendar == i)
                .child(mark(calendar.color))
                .child(calendar.name.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(cx, |editor| editor.draft.calendar = i)
                }))
        });
        let calendars: Vec<_> = calendars.collect();
        let chips = || div().flex().flex_wrap().gap(px(8.));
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
                    .child(editor.title.clone())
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
        let ask = editor.ask.map(|ask| {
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
            let question = div()
                .px(px(24.))
                .py(px(24.))
                .text_center()
                .text_size(px(15.))
                .child(question);
            let sheet = from_below(keyboard).bottom(px(0.)).child(question);
            let sheet = sheet.child(self.choices(answers, cx));
            div().absolute().size_full().child(shade(1.)).child(sheet)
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
        Self::press(if end { "end" } else { "start" })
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

    fn dial(
        &self,
        editor: &Editor,
        dial: Dial,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let words = self.words;
        let at = match dial {
            Dial::Time => editor.time_at,
            Dial::Date => editor.date_at,
        };
        let today = self.today() as i64;
        let view = cx.entity();
        let asked = editor.ask.is_some();
        // What is being set speaks in the colour of its calendar.
        let color = self.store.calendars[editor.draft.calendar].color;
        let scale = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let (x, y) = (f32::from(bounds.left()), f32::from(bounds.top()));
                let half = f32::from(bounds.size.width) / 2.;
                let middle = x + half;
                // Marks fade towards both ends, as on the round of a drum.
                let fade = |x: f32| (1. - ((x - middle) / half).abs().powi(2)).max(0.);
                match dial {
                    Dial::Time => {
                        let reach = (half / MINUTE) as i64 + 10;
                        let first = (at as i64 - reach).div_euclid(5) * 5;
                        for minute in (first..at as i64 + reach).step_by(5) {
                            let x = middle + (minute as f64 - at) as f32 * MINUTE;
                            let ink = c(INK).opacity(fade(x));
                            let hour = minute.rem_euclid(1440) / 60;
                            let (tall, strong) = match minute.rem_euclid(60) {
                                0 => (18., 0.9),
                                15 | 30 | 45 => (12., 0.5),
                                _ => (6., 0.3),
                            };
                            block(window, x - 0.5, y + 14., 1., tall, ink.opacity(strong));
                            if minute.rem_euclid(60) == 0 {
                                let text = match words.twelve {
                                    true => ((hour + 11) % 12 + 1).to_string(),
                                    false => format!("{hour:02}"),
                                };
                                label(window, cx, text, (x, y + 40.), 14., REGULAR, ink);
                            }
                        }
                        block(window, middle - 1.5, y + 6., 3., 30., c(color));
                    }
                    Dial::Date => {
                        let near = at.round() as i64;
                        let reach = (half / DAY) as i64 + 1;
                        for n in near - reach..=near + reach {
                            let x = middle + (n as f64 - at) as f32 * DAY;
                            let d = from_number(n as i32);
                            let ink = c(if n == near || n == today { INK } else { SOFT });
                            let ink = ink.opacity(fade(x));
                            let name = match d.day() {
                                1 => words.month_short(d),
                                _ => words.day_short(weekday(d)).to_lowercase(),
                            };
                            let number = format!("{:02}", d.day());
                            label(window, cx, number, (x, y + 16.), 17., MEDIUM, ink);
                            label(window, cx, name, (x, y + 38.), 13., REGULAR, ink);
                        }
                        block(window, middle - 9., y + 60., 18., 3., c(color));
                    }
                }
                if !asked {
                    listen_to_dial(view, dial, bounds, window);
                }
            },
        );
        let id = match dial {
            Dial::Time => "time-dial",
            Dial::Date => "date-dial",
        };
        div()
            .id(id)
            .debug_selector(|| id.into())
            .mt(px(10.))
            .h(px(70.))
            .w_full()
            .cursor_ew_resize()
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                this.dial_scrolled(dial, event, cx)
            }))
            .child(scale.size_full())
    }

    fn dial_scrolled(&mut self, dial: Dial, event: &ScrollEvent, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(20.));
        let over = matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled);
        let sideways = delta.x.abs() > delta.y.abs();
        let now = Instant::now();
        self.change(cx, |editor| {
            if sideways {
                let unit = if dial == Dial::Time { MINUTE } else { DAY };
                editor.turn(dial, -(f32::from(delta.x) / unit) as f64);
                editor.turned = Some(now);
            }
            if over {
                editor.turning = None;
            }
        });
        // A wheel does not say when it stops.
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(140))
                .await;
            this.update(cx, |this, cx| {
                this.change(cx, |editor| {
                    if editor.turned == Some(now) && editor.grab.is_none() {
                        editor.turning = None;
                    }
                })
            })
            .ok();
        })
        .detach();
    }
}

/// Lets the mouse drag a dial, and a tap on a mark bring it to the middle.
fn listen_to_dial(
    view: Entity<Calendar>,
    dial: Dial,
    bounds: gpui::Bounds<Pixels>,
    window: &mut Window,
) {
    let unit = if dial == Dial::Time { MINUTE } else { DAY };
    let middle = f32::from(bounds.center().x);
    let seen = window.content_mask().bounds.intersect(&bounds);
    let this = view.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble
            && event.button == MouseButton::Left
            && seen.contains(&event.position)
        {
            this.update(cx, |this, cx| {
                this.change(cx, |editor| {
                    let at = if dial == Dial::Time {
                        editor.time_at
                    } else {
                        editor.date_at
                    };
                    editor.grab = Some((dial, f32::from(event.position.x), at, false));
                })
            });
        }
    });
    let grabbed = move |this: &Calendar| match &this.sheet {
        Some(Sheet::Edit(editor)) => editor.grab.filter(|grab| grab.0 == dial),
        _ => None,
    };
    let this = view.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        this.update(cx, |this, cx| {
            let Some((_, from, stood, moved)) = grabbed(this) else {
                return;
            };
            let by = f32::from(event.position.x) - from;
            if moved || by.abs() > 3. {
                this.change(cx, |editor| {
                    editor.grab = Some((dial, from, stood, true));
                    let at = if dial == Dial::Time {
                        editor.time_at
                    } else {
                        editor.date_at
                    };
                    editor.turn(dial, stood - (by / unit) as f64 - at);
                });
            }
        });
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        view.update(cx, |this, cx| {
            let Some((.., moved)) = grabbed(this) else {
                return;
            };
            this.change(cx, |editor| {
                if !moved {
                    let (time_at, date_at) = (editor.time_at, editor.date_at);
                    editor.turn(dial, ((f32::from(event.position.x) - middle) / unit) as f64);
                    // The dial runs there instead of jumping.
                    (editor.time_at, editor.date_at) = (time_at, date_at);
                }
                (editor.grab, editor.turning) = (None, None);
            });
        });
    });
}

fn heading(text: &'static str) -> impl IntoElement {
    div()
        .pt(px(20.))
        .pb(px(10.))
        .text_size(px(13.))
        .text_color(c(SOFT))
        .child(text)
}

/// The bar of a calendar, as it stands beside its events.
fn mark(color: u32) -> impl IntoElement {
    div()
        .flex_none()
        .w(px(4.))
        .h(px(16.))
        .rounded(px(2.))
        .bg(c(color))
}

fn chip(id: gpui::ElementId, chosen: bool) -> gpui::Stateful<Div> {
    let (back, ink) = if chosen { (INK, BASE) } else { (RAISED, INK) };
    Calendar::press(id)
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

/// What darkens the screen behind a sheet.
fn shade(strength: f32) -> gpui::Stateful<Div> {
    div()
        .id("shade")
        .absolute()
        .size_full()
        .occlude()
        .bg(c(WELL).opacity(0.6 * strength))
}

fn from_below(keyboard: f32) -> Div {
    div()
        .absolute()
        .left(px(0.))
        .w_full()
        .pb(px(32. + keyboard))
        .rounded_t(px(28.))
        .bg(c(SHEET))
        .occlude()
}
