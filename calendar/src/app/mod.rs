//! The app: one screen with the dates above and the day on a sheet below.

pub mod motion;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use std::{fs, io};

use gpui::{
    App, Context, FocusHandle, Focusable, KeyBinding, ScrollHandle, SharedString, Subscription,
    Task, Window, actions, div, prelude::*, px,
};
use jiff::{ZonedDateTime, civil::DateTime};

use crate::components::buttons::press;
use crate::components::field::{self, chord};
use crate::components::look::*;
use crate::data::dates::*;
use crate::data::store::{self, Occurrence, Store};
use crate::device::denial::Denial;
use crate::device::feel::Feel;
use crate::device::icon;
use crate::device::prefs::{self, Prefs};
use crate::first_calendars;
use crate::screens::Sheet;
use crate::screens::link::Link;
use crate::words::Words;
use motion::{Pan, Rise, Slide, Zone};

actions!(calendar, [Back, New, Today, Earlier, Later, Save]);

/// The dates take this much when only the strip shows, and `PULL` more
/// when the sheet is pulled down from the month.
const STRIP: f32 = 104.;
pub const PULL: f32 = 252.;

pub struct Calendar {
    pub store: Store,
    pub prefs: Prefs,
    pub denial: Denial,
    pub words: Words,
    pub feel: Feel,
    pub focus: FocusHandle,
    pub now: DateTime,
    /// Nothing moves by itself: for tests.
    pub still: bool,
    pub day: i32,
    /// The month that shows when the sheet is down, and whether its whole
    /// year does instead.
    pub month: i32,
    pub wide: bool,
    pub years: bool,
    pub strip: Slide,
    pub page: Slide,
    pub grid: Slide,
    pub pull: Slide,
    pub pan: Pan,
    pub scrolls: RefCell<HashMap<i32, ScrollHandle>>,
    pub sheet: Option<Sheet>,
    /// How the sheet comes up, and a question over it.
    pub rise: Rise,
    pub question: Rise,
    /// Folder names of the calendars that are switched off.
    pub hidden: HashSet<String>,
    /// The link that was tapped, until it opens or not.
    pub link: Option<Link>,
    pub trouble: Option<SharedString>,
    pub top: f32,
    /// How much of the window the on-screen keyboard takes.
    pub keyboard: f32,
    /// When something was last asked over a page with fields.
    pub asked: Option<Instant>,
    _clock: Task<()>,
    _watch: Vec<Subscription>,
}

pub fn bind_keys(cx: &mut App) {
    let browse = Some("Browse");
    cx.bind_keys([
        // Denial's Back gesture arrives as this key.
        KeyBinding::new("back", Back, None),
        KeyBinding::new("escape", Back, None),
        KeyBinding::new("enter", Save, None),
        KeyBinding::new(chord!("n"), New, browse),
        KeyBinding::new("t", Today, browse),
        KeyBinding::new("left", Earlier, browse),
        KeyBinding::new("right", Later, browse),
    ]);
    field::bind_keys(cx);
}

impl Focusable for Calendar {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Calendar {
    /// `fixed` stops the clock at a time, for tests.
    pub fn new(
        store: Store,
        prefs: Prefs,
        fixed: Option<DateTime>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let now = fixed.unwrap_or_else(store::now);
        let denial = Denial::read();
        let mut watch = vec![cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                return;
            }
            // The phone may have slept through the minutes.
            if !this.still {
                this.tick();
            }
            // And Denial may have been set another way.
            this.denial = Denial::read();
            this.follow();
            cx.notify();
            // Something else may have changed the files meanwhile.
            if this.sheet.is_none() {
                let read = this.store.reload();
                this.report(read);
            }
        })];
        if window.handle_system_insets() {
            watch.push(cx.observe_system_insets(window, |this, window, cx| {
                this.top = f32::from(window.system_insets().top);
                cx.notify();
            }));
        }
        if window.handle_keyboard_inset() {
            watch.push(cx.observe_keyboard_inset(window, |this, window, cx| {
                this.keyboard = f32::from(window.keyboard_inset().height);
                cx.notify();
            }));
        }
        let clock = cx.spawn(async move |this, cx| {
            while fixed.is_none() {
                let left = 60 - ZonedDateTime::now().second() as u64;
                cx.background_executor()
                    .timer(Duration::from_secs(left))
                    .await;
                let ticked = this.update(cx, |this, cx| {
                    this.tick();
                    cx.notify();
                });
                if ticked.is_err() {
                    return;
                }
            }
        });
        let hidden = fs::read_to_string(store::default_root().join(".notboring-hidden"));
        let this = Calendar {
            store,
            words: Words::new(&prefs, &denial),
            feel: Feel::new(&prefs, &denial, fixed.is_some()),
            prefs,
            denial,
            focus: cx.focus_handle(),
            now,
            still: fixed.is_some(),
            day: day_number(now.date()),
            month: month_number(now.date()),
            wide: false,
            years: false,
            strip: Slide::default(),
            page: Slide::default(),
            grid: Slide::default(),
            pull: Slide::default(),
            pan: Pan::default(),
            scrolls: Default::default(),
            sheet: None,
            rise: Rise::default(),
            question: Rise::default(),
            hidden: hidden
                .unwrap_or_default()
                .lines()
                .map(String::from)
                .collect(),
            link: None,
            trouble: None,
            top: f32::from(window.system_insets().top),
            keyboard: 0.,
            asked: None,
            _clock: clock,
            _watch: watch,
        };
        window.focus(&this.focus, cx);
        if !this.still {
            icon::show_day(now.day());
        }
        this
    }

    fn tick(&mut self) {
        let now = store::now();
        if now.date() != self.now.date() {
            icon::show_day(now.day());
        }
        self.now = now;
    }

    pub fn today(&self) -> i32 {
        day_number(self.now.date())
    }

    /// Takes over what the settings say.
    fn follow(&mut self) {
        self.words = Words::new(&self.prefs, &self.denial);
        self.feel.follow(&self.prefs, &self.denial);
    }

    pub fn set(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Prefs)) {
        change(&mut self.prefs);
        let saved = self.prefs.save(&prefs::default_file());
        self.report(saved);
        self.follow();
        cx.notify();
    }

    pub fn report(&mut self, result: io::Result<()>) {
        if let Err(error) = result {
            let text = self.words.pick(
                "Не удалось сохранить или прочитать",
                "Could not save or read",
            );
            self.trouble = Some(format!("{text}: {error}").into());
        }
    }

    /// What is on day `n` in the calendars that are switched on.
    pub fn on_day(&self, n: i32) -> Vec<Occurrence> {
        let mut all = self.store.day(n);
        if !self.hidden.is_empty() {
            all.retain(|o| !self.hidden.contains(&self.folder(o.event.calendar)));
        }
        all
    }

    pub fn folder(&self, calendar: usize) -> String {
        let name = self.store.calendars[calendar].path.file_name();
        name.unwrap_or_default().to_string_lossy().into_owned()
    }

    /// The name of a calendar. Those the first start made go by the
    /// language of the app until someone names them.
    pub fn calendar_name(&self, i: usize) -> SharedString {
        let name = &self.store.calendars[i].name;
        if self.store.calendars[i].named {
            return name.clone().into();
        }
        let folder = self.folder(i);
        let made = folder
            .strip_prefix("notboring-")
            .and_then(|n| n.parse::<usize>().ok());
        let own = |russian| {
            let words = Words {
                russian,
                ..self.words
            };
            Some(first_calendars(words).get(made?.checked_sub(1)?)?.0)
        };
        match own(self.words.russian) {
            Some(here) if [own(true), own(false)].contains(&Some(name)) => here.into(),
            _ => name.clone().into(),
        }
    }

    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        if self.trouble.take().is_some() {
            cx.notify();
        } else if self.sheet.is_some() {
            self.sheet_back(window, cx);
        } else if self.years {
            self.years = false;
            cx.notify();
        } else if self.wide {
            self.set_wide(false, cx);
        } else {
            cx.propagate();
        }
    }

    pub fn go_today(&mut self, _: &Today, _: &mut Window, cx: &mut Context<Self>) {
        self.years = false;
        self.go_to(self.today(), cx);
        self.rewind();
    }

    pub fn new_event(&mut self, _: &New, window: &mut Window, cx: &mut Context<Self>) {
        let hour = (self.now.hour() as i64 + 1).min(23);
        self.edit_new(self.day as i64 * 1440 + hour * 60, 60, window, cx);
    }

    /// Whether something on screen still has a way to go.
    pub fn in_motion(&self) -> bool {
        let slides = [&self.strip, &self.page, &self.grid, &self.pull];
        self.rise.moving() || self.question.moving() || slides.iter().any(|slide| slide.moving())
    }

    fn trouble_note(&self, text: SharedString, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        press("trouble")
            .absolute()
            .bottom(px(40.))
            .left(px(16.))
            .right(px(16.))
            .p(px(16.))
            .rounded(px(16.))
            .bg(c(RAISED))
            .text_color(c(DANGER))
            .text_size(px(14.))
            .child(text)
            .on_click(cx.listener(|this, _, _, cx| {
                this.trouble = None;
                cx.notify();
            }))
    }
}

impl Render for Calendar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for slide in [
            &mut self.strip,
            &mut self.page,
            &mut self.grid,
            &mut self.pull,
        ] {
            slide.advance(window);
        }
        let width = f32::from(window.viewport_size().width);
        let open = self.openness();
        let dates = div()
            .id("dates")
            .absolute()
            .top(px(self.top))
            .left(px(0.))
            .w_full()
            .h(px(STRIP + open * PULL))
            .overflow_hidden()
            // One gives way before the other comes.
            .children((open < 0.5).then(|| self.strip_view(width, cx).opacity(1. - 2. * open)))
            .children((open > 0.5).then(|| self.grid_view(width, cx).opacity(2. * open - 1.)))
            .on_scroll(cx.listener(move |this, event, _, cx| {
                let zone = if this.openness() > 0.5 {
                    Zone::Grid
                } else {
                    Zone::Strip
                };
                this.panned(zone, event, width, cx)
            }));
        let sheet = div()
            .absolute()
            .top(px(self.top + STRIP + open * PULL))
            .bottom(px(0.))
            .left(px(0.))
            .w_full()
            .rounded_t(px(28.))
            .bg(c(SHEET))
            .child(self.day_view(width, cx));
        let context = if self.sheet.is_some() {
            "Sheet"
        } else {
            "Browse"
        };
        div()
            .key_context(context)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::back))
            .on_action(cx.listener(Self::new_event))
            .on_action(cx.listener(Self::go_today))
            .on_action(cx.listener(|this, _: &Earlier, _, cx| this.go_to(this.day - 1, cx)))
            .on_action(cx.listener(|this, _: &Later, _, cx| this.go_to(this.day + 1, cx)))
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save(window, cx)))
            .relative()
            .size_full()
            .bg(c(BASE))
            .text_color(c(INK))
            .font_family(FONT)
            .font_features(features())
            .child(dates)
            .child(sheet)
            .children(self.sheet_layer(self.keyboard, window, cx))
            .children(self.trouble.clone().map(|text| self.trouble_note(text, cx)))
    }
}
