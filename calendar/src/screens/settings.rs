//! The page of settings.

use std::env;
use std::path::Path;

use gpui::{AnyElement, Context, Div, SharedString, div, prelude::*, px};

use crate::app::Calendar;
use crate::components::buttons::{chip, chips, press, sign, text_button};
use crate::components::form::{heading, switch_line};
use crate::components::look::*;
use crate::data::store::default_root;
use crate::device::feel::Click;
use crate::device::prefs::{Language, Prefs};
use crate::{NAME, REPOSITORY};

impl Calendar {
    pub(super) fn settings_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let words = self.words;
        let done = text_button("done", words.pick("Готово", "Done"))
            .font_weight(MEDIUM)
            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)));
        let header = div()
            .flex_none()
            .pt(px(self.top + 6.))
            .px(px(12.))
            .flex()
            .justify_end()
            .child(done);
        let note = |text: SharedString| {
            div()
                .pt(px(4.))
                .text_size(px(13.))
                .line_height(px(19.))
                .text_color(c(SOFT))
                .child(text)
        };
        let language = [
            (words.pick("Как в системе", "System"), None),
            ("English", Some(Language::English)),
            ("Русский", Some(Language::Russian)),
        ];
        let language = language.map(|(text, language)| {
            let chosen = self.prefs.language == language;
            (text, chosen, move |prefs: &mut Prefs| {
                prefs.language = language
            })
        });
        let hours = [
            (words.pick("24 часа", "24 hours"), false),
            (words.pick("12 часов", "12 hours"), true),
        ];
        let hours = hours.map(|(text, twelve)| {
            let set = move |prefs: &mut Prefs| prefs.twelve = Some(twelve);
            (text, words.twelve == twelve, set)
        });
        let week = [0, 6].map(|day| {
            let set = move |prefs: &mut Prefs| prefs.week_start = Some(day);
            (words.day_name(day), words.week_start == day, set)
        });
        let vibration = switch_line(
            "vibration",
            None,
            words.pick("Вибрация", "Vibration"),
            self.prefs.vibration,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.set(cx, |prefs| prefs.vibration = !prefs.vibration);
            this.sample();
        }));
        let clicks = switch_line(
            "clicks",
            None,
            words.pick("Щелчки", "Clicks"),
            self.prefs.clicks,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.set(cx, |prefs| prefs.clicks = !prefs.clicks);
            this.sample();
        }));
        let hushed = match (self.denial.vibration == 0., self.denial.silent) {
            (false, false) => None,
            (true, false) => Some(words.pick(
                "Вибрация выключена в настройках телефона.",
                "Vibration is off in the phone's settings.",
            )),
            (false, true) => Some(words.pick(
                "Телефон в беззвучном режиме, щелчков не будет.",
                "The phone is silent, so there are no clicks.",
            )),
            (true, true) => Some(words.pick(
                "Звук и вибрация выключены в настройках телефона.",
                "Sound and vibration are off in the phone's settings.",
            )),
        };
        let kept = format!(
            "{} {}",
            words.pick("События лежат файлами .ics в", "Events are .ics files in"),
            short(&default_root())
        );
        let source = press("source")
            .h(px(54.))
            .flex()
            .items_center()
            .gap(px(12.))
            .text_size(px(16.))
            .child(words.pick("Исходный код на GitHub", "Source code on GitHub"))
            .child(sign("away.svg", 12., SOFT))
            .on_click(cx.listener(|this, _, _, cx| this.ask_link(REPOSITORY.into(), cx)));
        let title = div()
            .pt(px(8.))
            .text_size(px(33.))
            .child(words.pick("Настройки", "Settings"));
        let page = div()
            .id("settings-page")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .child(
                div()
                    .px(px(24.))
                    .pb(px(48.))
                    .child(title)
                    .child(heading(words.pick("Календари", "Calendars")))
                    .children(self.calendar_lines(cx))
                    .child(heading(words.pick("Язык", "Language")))
                    .child(self.options("language", language, cx))
                    .child(heading(words.pick("Время", "Time")))
                    .child(self.options("hours", hours, cx))
                    .child(heading(
                        words.pick("Неделя начинается", "The week starts on"),
                    ))
                    .child(self.options("week", week, cx))
                    .child(heading(words.pick(
                        "Отклик, когда крутишь время",
                        "Feedback when time is turned",
                    )))
                    .child(vibration)
                    .child(clicks)
                    .children(hushed.map(|text| note(text.into())))
                    .child(heading(words.pick("О приложении", "About")))
                    .child(
                        div()
                            .text_size(px(16.))
                            .child(format!("{NAME} {}", env!("CARGO_PKG_VERSION"))),
                    )
                    .child(source)
                    .child(note(kept.into())),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(page)
            .into_any_element()
    }

    /// Chips of which one is chosen, and what each sets.
    fn options<const N: usize>(
        &self,
        id: &'static str,
        all: [(&'static str, bool, impl Fn(&mut Prefs) + 'static); N],
        cx: &mut Context<Self>,
    ) -> Div {
        let all = all.into_iter().enumerate().map(|(i, (text, chosen, set))| {
            chip((id, i), chosen)
                .child(text)
                .on_click(cx.listener(move |this, _, _, cx| this.set(cx, &set)))
        });
        chips().children(all)
    }

    /// Lets a switch that was just turned on be felt and heard.
    fn sample(&self) {
        self.feel.click(Click::Firm);
    }
}

/// A path as people write it, with `~` for the home folder.
fn short(path: &Path) -> String {
    let home = env::var_os("HOME").unwrap_or_default();
    match path.strip_prefix(&home) {
        Ok(rest) if !home.is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}
