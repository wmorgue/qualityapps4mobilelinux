//! The calendars in the settings, and the page one of them is named,
//! coloured and deleted on.

use std::fs;
use std::time::Duration;

use gpui::{
    AnyElement, Context, Div, Entity, Focusable, SharedString, Subscription, Task, Window, div,
    prelude::*, px,
};

use super::Sheet;
use crate::app::Calendar;
use crate::components::buttons::{color_dot, press, sign, text_button, wide_button};
use crate::components::field::Field;
use crate::components::form::{Lever, heading, mark};
use crate::components::look::*;
use crate::components::panels::{from_below, question, shade};
use crate::data::store::default_root;

/// Typing has to rest this long before the name goes to its file.
const REST: Duration = Duration::from_millis(400);

pub struct Page {
    /// Which calendar it is; none yet while a new one is made.
    calendar: Option<usize>,
    pub name: Entity<Field>,
    color: u32,
    /// Where a colour of one's own is typed, once it was asked for.
    pub hex: Option<(Entity<Field>, Subscription)>,
    /// What was typed there when "Done" found it is not a colour.
    refused: Option<SharedString>,
    pub deleting: bool,
    /// The name shown everywhere is not in its file yet.
    unsaved: Option<Task<()>>,
    _watch: Subscription,
}

impl Calendar {
    pub(super) fn calendar_lines(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let calendars = self.store.calendars.iter().enumerate();
        let line = |(i, calendar): (usize, &crate::data::store::Calendar)| {
            let shown = !self.hidden.contains(&self.folder(i));
            // The name leads to the calendar's page, the switch only shows
            // or hides it.
            let name = press(("calendar-page", i))
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(mark(calendar.color))
                .child(div().min_w(px(0.)).truncate().child(self.calendar_name(i)))
                .child(sign("chevron.svg", 12., SOFT))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.open_calendar(Some(i), window, cx)),
                );
            let lever = press(("calendar", i))
                .h_full()
                .pl(px(16.))
                .flex()
                .items_center()
                .child(Lever { on: shown })
                .on_click(cx.listener(move |this, _, _, cx| this.show_or_hide(i, cx)));
            div()
                .h(px(54.))
                .flex()
                .items_center()
                .text_size(px(16.))
                .child(name)
                .child(lever)
        };
        let mut lines: Vec<_> = calendars.map(line).collect();
        let add = press("calendar-new")
            .h(px(54.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(16.))
            .text_color(c(SOFT))
            .child(sign("plus.svg", 12., SOFT).ml(px(-4.)))
            .child(self.words.pick("Добавить календарь", "Add calendar"))
            .on_click(cx.listener(|this, _, window, cx| this.open_calendar(None, window, cx)));
        lines.push(div().child(add));
        lines
    }

    fn show_or_hide(&mut self, calendar: usize, cx: &mut Context<Self>) {
        let folder = self.folder(calendar);
        if !self.hidden.remove(&folder) {
            self.hidden.insert(folder);
        }
        self.keep_hidden();
        cx.notify();
    }

    fn keep_hidden(&mut self) {
        let names: Vec<_> = self.hidden.iter().map(String::as_str).collect();
        let file = default_root().join(".notboring-hidden");
        let saved = fs::write(file, names.join("\n"));
        self.report(saved);
    }

    pub fn open_calendar(
        &mut self,
        calendar: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let words = self.words;
        let name = calendar.map(|i| self.calendar_name(i)).unwrap_or_default();
        let placeholder = words.pick("Название", "Name");
        let field = cx.new(|cx| Field::new(&name, placeholder, 28., window, cx));
        let color = match calendar {
            Some(i) => self.store.calendars[i].color,
            // The first colour nothing has yet.
            None => {
                let used = |color: &&u32| self.store.calendars.iter().any(|c| c.color == **color);
                *PALETTE.iter().find(|color| !used(color)).unwrap_or(&BLUE)
            }
        };
        if calendar.is_none() {
            window.focus(&field.focus_handle(cx), cx);
        }
        let watch = cx.observe(&field, |this, _, cx| this.name_typed(cx));
        let page = Page {
            calendar,
            name: field,
            color,
            hex: None,
            refused: None,
            deleting: false,
            unsaved: None,
            _watch: watch,
        };
        self.open_sheet(Sheet::Calendar(Box::new(page)), cx);
    }

    /// The new name is everywhere at once; its file follows a moment later.
    fn name_typed(&mut self, cx: &mut Context<Self>) {
        let Some(Sheet::Calendar(page)) = &self.sheet else {
            return;
        };
        let name = page.name.read(cx).text.trim().to_string();
        let Some(i) = page.calendar else {
            return;
        };
        if name.is_empty() || self.calendar_name(i) == name {
            return;
        }
        let calendar = &mut self.store.calendars[i];
        (calendar.name, calendar.named) = (name, true);
        let later = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REST).await;
            this.update(cx, |this, _| this.keep_name()).ok();
        });
        if let Some(Sheet::Calendar(page)) = &mut self.sheet {
            page.unsaved = Some(later);
        }
        cx.notify();
    }

    fn keep_name(&mut self) {
        if let Some(Sheet::Calendar(page)) = &mut self.sheet
            && page.unsaved.take().is_some()
            && let Some(i) = page.calendar
        {
            let saved = self.store.keep_name(i);
            self.report(saved);
        }
    }

    /// Back to the settings, or from the question to the page.
    pub(super) fn calendar_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_name();
        match &mut self.sheet {
            Some(Sheet::Calendar(page)) if page.deleting => page.deleting = false,
            _ => {
                window.focus(&self.focus, cx);
                self.sheet = Some(Sheet::Settings);
                self.risen = None;
            }
        }
        cx.notify();
    }

    /// What the word at the top right does.
    pub(crate) fn calendar_done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sheet::Calendar(page)) = &self.sheet else {
            return;
        };
        if page.deleting {
            return;
        }
        if let Some((hex, _)) = &page.hex {
            let text = hex.read(cx).text.clone();
            if !text.trim().is_empty() && read_hex(&text).is_none() {
                if let Some(Sheet::Calendar(page)) = &mut self.sheet {
                    page.refused = Some(text);
                }
                return cx.notify();
            }
        }
        if page.calendar.is_none() {
            let name = page.name.read(cx).text.trim().to_string();
            if name.is_empty() {
                return;
            }
            let added = self.store.add_calendar(&name, page.color);
            let failed = added.is_err();
            self.report(added);
            if failed {
                return cx.notify();
            }
        }
        self.calendar_back(window, cx);
    }

    fn paint_calendar(&mut self, color: u32, cx: &mut Context<Self>) {
        let Some(Sheet::Calendar(page)) = &mut self.sheet else {
            return;
        };
        page.color = color;
        if let Some(i) = page.calendar {
            let saved = self.store.set_color(i, color);
            self.report(saved);
        }
        cx.notify();
    }

    /// One of the dots: what was being typed is no longer wanted.
    fn choose_color(&mut self, color: u32, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Sheet::Calendar(page)) = &mut self.sheet
            && page.hex.take().is_some()
        {
            window.focus(&self.focus, cx);
        }
        self.paint_calendar(color, cx);
    }

    fn type_color(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sheet::Calendar(page)) = &mut self.sheet else {
            return;
        };
        if page.hex.is_none() {
            let own = !PALETTE.contains(&page.color);
            let now = own.then(|| format!("#{:06X}", page.color));
            let now = now.unwrap_or_default();
            let field = cx.new(|cx| Field::new(&now, "#123456", 20., window, cx));
            let watch = cx.observe(&field, |this, field, cx| {
                let Some(Sheet::Calendar(page)) = &this.sheet else {
                    return;
                };
                match read_hex(&field.read(cx).text) {
                    Some(color) if color != page.color => this.paint_calendar(color, cx),
                    _ => cx.notify(),
                }
            });
            page.hex = Some((field, watch));
        }
        if let Some((field, _)) = &page.hex {
            field.update(cx, |field, cx| field.start_typing(window, cx));
        }
        cx.notify();
    }

    fn ask_to_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_name();
        if let Some(Sheet::Calendar(page)) = &mut self.sheet {
            page.deleting = true;
        }
        self.hide_keyboard(window, cx);
    }

    fn delete_calendar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sheet::Calendar(page)) = &mut self.sheet else {
            return;
        };
        page.deleting = false;
        if let Some(i) = page.calendar {
            let folder = self.folder(i);
            let deleted = self.store.remove_calendar(i);
            if deleted.is_ok() {
                // Places have moved up: this page has none any more.
                self.sheet = Some(Sheet::Settings);
                window.focus(&self.focus, cx);
                if self.hidden.remove(&folder) {
                    self.keep_hidden();
                }
            }
            self.report(deleted);
        }
        cx.notify();
    }

    pub(super) fn calendar_page(
        &self,
        page: &Page,
        clear: bool,
        keyboard: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let words = self.words;
        let new = page.calendar.is_none();
        let back = match new {
            true => words.pick("Отмена", "Cancel"),
            false => words.pick("Настройки", "Settings"),
        };
        let done = match new {
            true => words.pick("Добавить", "Add"),
            false => words.pick("Готово", "Done"),
        };
        let nameless = new && page.name.read(cx).text.trim().is_empty();
        let header = div()
            .flex_none()
            .pt(px(self.top + 6.))
            .px(px(12.))
            .flex()
            .justify_between()
            .child(
                text_button("calendar-back", back)
                    .text_color(c(SOFT))
                    .on_click(cx.listener(|this, _, window, cx| this.calendar_back(window, cx))),
            )
            .child(
                text_button("calendar-done", done)
                    .font_weight(MEDIUM)
                    .when(nameless, |d| d.text_color(c(SOFT)))
                    .on_click(cx.listener(|this, _, window, cx| this.calendar_done(window, cx))),
            );
        let colors = PALETTE.into_iter().enumerate().map(|(i, color)| {
            color_dot(("color", i), Some(color), color == page.color).on_click(
                cx.listener(move |this, _, window, cx| this.choose_color(color, window, cx)),
            )
        });
        let mut colors: Vec<_> = colors.collect();
        let own = (!PALETTE.contains(&page.color)).then_some(page.color);
        colors.push(
            color_dot("color-own", own, own.is_some())
                .on_click(cx.listener(|this, _, window, cx| this.type_color(window, cx))),
        );
        let hex = page.hex.as_ref().map(|(field, _)| {
            let text = &field.read(cx).text;
            let wrong = page.refused.as_ref() == Some(text);
            let hint = words.pick(
                "Шесть знаков: цифры и буквы от A до F",
                "Six characters: digits and letters A to F",
            );
            div()
                .pt(px(12.))
                .child(div().debug_selector(|| "hex".into()).child(field.clone()))
                .child(
                    div()
                        .pt(px(4.))
                        .text_size(px(13.))
                        .text_color(c(if wrong { DANGER } else { SOFT }))
                        .child(hint),
                )
        });
        let delete = match (new, self.store.calendars.len()) {
            (true, _) => None,
            (_, 1) => Some(
                div()
                    .text_size(px(13.))
                    .text_color(c(SOFT))
                    .child(words.pick(
                        "Это единственный календарь, его удалить нельзя.",
                        "This is the only calendar, so it cannot be deleted.",
                    )),
            ),
            _ => Some(
                div().child(
                    wide_button(words.pick("Удалить календарь", "Delete calendar"), DANGER)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.ask_to_delete(window, cx)),
                        ),
                ),
            ),
        };
        let form = div()
            .px(px(24.))
            .pt(px(14.))
            .child(
                div()
                    .debug_selector(|| "calendar-name".into())
                    .child(page.name.clone()),
            )
            .child(heading(words.pick("Цвет", "Colour")))
            .child(div().ml(px(-8.)).flex().children(colors))
            .children(hex)
            .children(delete.map(|delete| delete.mt(px(32.))));
        let ask = (page.deleting && clear)
            .then_some(page.calendar)
            .flatten()
            .map(|i| {
                let name = self.calendar_name(i);
                let title =
                    words.pick("Вы точно хотите удалить", "Are you sure you want to delete");
                let text = words.pick(
                    "При удалении этого календаря пропадут все существующие записи \
                     без возможности восстановления.",
                    "All events in this calendar will be deleted and cannot be restored.",
                );
                let quoted = match words.russian {
                    true => format!("{title} «{name}»?"),
                    false => format!("{title} “{name}”?"),
                };
                let keep = wide_button(words.pick("Отмена", "Cancel"), INK)
                    .flex_1()
                    .on_click(cx.listener(|this, _, window, cx| this.calendar_back(window, cx)));
                let delete = wide_button(words.pick("Удалить", "Delete"), DANGER)
                    .flex_1()
                    .on_click(cx.listener(|this, _, window, cx| this.delete_calendar(window, cx)));
                let buttons = div()
                    .px(px(16.))
                    .flex()
                    .gap(px(8.))
                    .child(keep)
                    .child(delete);
                let panel = from_below(keyboard)
                    .bottom(px(0.))
                    .child(question(quoted, Some(text)))
                    .child(buttons);
                let shade = shade(1.)
                    .on_click(cx.listener(|this, _, window, cx| this.calendar_back(window, cx)));
                div()
                    .absolute()
                    .top(px(0.))
                    .left(px(0.))
                    .size_full()
                    .child(shade)
                    .child(panel)
            });
        div()
            .relative()
            .size_full()
            .child(header)
            .child(form)
            .children(ask)
            .into_any_element()
    }
}
