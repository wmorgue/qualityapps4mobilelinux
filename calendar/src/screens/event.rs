//! An event as it is read, and how it is deleted.

use std::rc::Rc;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};

use super::{Act, Sheet};
use crate::app::Calendar;
use crate::components::buttons::{press, sign};
use crate::components::form::mark;
use crate::components::look::*;
use crate::data::link;
use crate::data::store::{Draft, Occurrence, Span};

impl Calendar {
    pub fn open_event(&mut self, occurrence: Occurrence, cx: &mut Context<Self>) {
        self.open_sheet(
            Sheet::Event {
                occurrence,
                deleting: false,
            },
            cx,
        );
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

    pub(super) fn event_sheet(
        &self,
        o: &Occurrence,
        deleting: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
        // One that no browser opens is only shown.
        let link = (!o.event.link.is_empty()).then(|| match link::read(&o.event.link) {
            Some(address) => press("event-link")
                .h(px(44.))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .child(link::shown(&address).to_string()),
                )
                .child(sign("away.svg", 12., SOFT))
                .on_click(cx.listener(move |this, _, _, cx| this.ask_link(address.clone(), cx)))
                .into_any_element(),
            None => line(o.event.link.clone()).truncate().into_any_element(),
        });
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
                    .child(line(self.calendar_name(o.event.calendar).into())),
            )
            .children((!o.event.notes.is_empty()).then(|| {
                div()
                    .id("notes")
                    .mt(px(8.))
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .child(o.event.notes.clone())
            }));
        let about = about.children(link);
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
}
