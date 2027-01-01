//! The screens, and what comes up over them.

pub mod calendars;
pub mod dates;
pub mod day;
pub mod editor;
pub mod event;
pub mod settings;

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, Div, Window, div, prelude::*, px};

use crate::app::Calendar;
use crate::components::buttons::wide_button;
use crate::components::panels::{from_below, full, shade};
use crate::data::store::Occurrence;
use editor::Editor;

/// Seconds a panel takes to come up.
const RISE: f32 = 0.28;
/// The longest a question waits for the keyboard to go.
const WAIT: Duration = Duration::from_millis(500);

pub enum Sheet {
    Event {
        occurrence: Occurrence,
        deleting: bool,
    },
    Edit(Box<Editor>),
    Settings,
    /// One calendar, over the settings.
    Calendar(Box<calendars::Page>),
}

type Act = Rc<dyn Fn(&mut Calendar, &mut Window, &mut Context<Calendar>)>;

impl Calendar {
    pub fn open_sheet(&mut self, sheet: Sheet, cx: &mut Context<Self>) {
        self.risen = (!self.still).then(Instant::now);
        self.sheet = Some(sheet);
        cx.notify();
    }

    pub(crate) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.sheet, self.link) = (None, None);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub fn sheet_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.link.take().is_some() {
            return cx.notify();
        }
        match &mut self.sheet {
            Some(Sheet::Edit(_)) => self.editor_back(window, cx),
            Some(Sheet::Calendar(_)) => self.calendar_back(window, cx),
            Some(Sheet::Event { deleting, .. }) if *deleting => {
                *deleting = false;
                cx.notify();
            }
            _ => self.close(window, cx),
        }
    }

    /// Takes the cursor out of a field, and with it the on-screen keyboard,
    /// before something is asked.
    fn hide_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.asked = Some(Instant::now());
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Whether a question may come up: not while the keyboard is on its way
    /// down, but not later than `WAIT` either.
    fn clear_of_keyboard(&self, keyboard: f32, window: &Window) -> bool {
        let waits = keyboard > 0. && self.asked.is_some_and(|at| at.elapsed() < WAIT);
        if waits {
            window.request_animation_frame();
        }
        !waits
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
        let clear = self.clear_of_keyboard(keyboard, window);
        let size = window.viewport_size();
        let (width, height) = (f32::from(size.width), f32::from(size.height));
        if let Some(Sheet::Calendar(page)) = &self.sheet {
            // It comes from the side, over the settings it belongs to.
            let page = self.calendar_page(page, clear, keyboard, cx);
            let layer = div()
                .absolute()
                .size_full()
                .child(full(0., height).child(self.settings_page(cx)))
                .child(full(0., height).left(px((1. - come) * width)).child(page));
            return Some(layer.into_any_element());
        }
        let (whole, content) = match self.sheet.as_ref()? {
            Sheet::Event {
                occurrence,
                deleting,
            } => (false, self.event_sheet(occurrence, *deleting, cx)),
            Sheet::Settings => (true, self.settings_page(cx)),
            Sheet::Edit(editor) => (true, self.editor_sheet(editor, clear, keyboard, cx)),
            Sheet::Calendar(_) => return None,
        };
        let down = (1. - come) * if whole { height } else { 320. };
        let dim = shade(come).on_click(cx.listener(move |this, _, window, cx| {
            if !whole {
                this.close(window, cx);
            }
        }));
        let sheet = match whole {
            true => full(down, height),
            false => from_below(0.).bottom(px(-down)),
        };
        Some(
            div()
                .absolute()
                .size_full()
                .child(dim)
                .child(sheet.child(content))
                .into_any_element(),
        )
    }

    /// A column of wide buttons.
    fn choices(&self, all: Vec<(&'static str, u32, Act)>, cx: &mut Context<Self>) -> Div {
        let buttons = all.into_iter().map(|(text, color, act)| {
            wide_button(text, color)
                .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx)))
        });
        div()
            .px(px(16.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(buttons)
    }
}
