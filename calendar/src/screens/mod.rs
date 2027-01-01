//! The screens, and what comes up over them.

pub mod calendars;
pub mod dates;
pub mod day;
pub mod editor;
pub mod event;
pub mod link;
pub mod settings;

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, Div, Window, div, prelude::*, px};

use crate::app::Calendar;
use crate::components::buttons::wide_button;
use crate::components::panels::{from_below, full, rising, shade};
use crate::data::store::Occurrence;
use editor::Editor;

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
        self.rise.start(self.still);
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
        let clear = self.clear_of_keyboard(keyboard, window);
        let asks = self.link.is_some()
            || match &self.sheet {
                Some(Sheet::Edit(editor)) => editor.asks(),
                Some(Sheet::Calendar(page)) => page.deleting,
                _ => false,
            };
        self.question.show(asks && clear, self.still);
        let come = self.rise.advance(window);
        let question = self.question.advance(window);
        // How far a question has come, if one may be there at all.
        let asking = clear.then_some(question);
        let still = self.still;
        if let Some(Sheet::Edit(editor)) = &mut self.sheet
            && editor.settle(still)
        {
            window.request_animation_frame();
        }
        let layer = div().absolute().top(px(0.)).left(px(0.)).size_full();
        let layer = match self.sheet.as_ref()? {
            Sheet::Calendar(page) => {
                // It comes from the side, over the settings it belongs to.
                let aside = (1. - come) * f32::from(window.viewport_size().width);
                let page = self.calendar_page(page, asking, keyboard, cx);
                layer
                    .child(full(0.).child(self.settings_page(cx)))
                    .child(full(aside).child(page))
            }
            Sheet::Event {
                occurrence,
                deleting,
            } => {
                let content = self.event_sheet(occurrence, *deleting, cx);
                let dim =
                    shade(come).on_click(cx.listener(|this, _, window, cx| this.close(window, cx)));
                layer
                    .child(dim)
                    .child(rising(from_below(0.).child(content), come))
            }
            Sheet::Settings => {
                let page = full(0.).child(self.settings_page(cx));
                layer.child(shade(come)).child(rising(page, come))
            }
            Sheet::Edit(editor) => {
                let page = full(0.).child(self.editor_sheet(editor, asking, keyboard, cx));
                layer.child(shade(come)).child(rising(page, come))
            }
        };
        let link = self.link.as_ref().zip(asking);
        let link = link.map(|(link, come)| self.link_panel(link, come, cx));
        Some(layer.children(link).into_any_element())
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
