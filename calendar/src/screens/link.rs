//! What is asked before a link leads out of the app.

use gpui::{Context, Stateful, div, prelude::*, px};

use crate::app::Calendar;
use crate::components::buttons::wide_button;
use crate::components::look::*;
use crate::components::panels::{from_below, over, pair, question, shade};
use crate::data::link::shown;
use crate::device::browser::{self, Browser};

/// A link that was tapped, and what would open it, if anything would.
pub struct Link {
    pub address: String,
    pub browser: Option<Browser>,
}

impl Calendar {
    pub(super) fn ask_link(&mut self, address: String, cx: &mut Context<Self>) {
        let browser = browser::find();
        self.link = Some(Link { address, browser });
        cx.notify();
    }

    pub(super) fn link_panel(
        &self,
        link: &Link,
        come: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let words = self.words;
        let address = shown(&link.address);
        let leave = |text| {
            wide_button(text, INK).on_click(cx.listener(|this, _, _, cx| {
                this.link = None;
                cx.notify();
            }))
        };
        let (title, text, buttons) = match &link.browser {
            Some(browser) => {
                let open = wide_button(words.pick("Открыть", "Open"), INK).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(link) = this.link.take() {
                            cx.open_url(&link.address);
                        }
                        cx.notify();
                    },
                ));
                let title = match &browser.name {
                    Some(name) if words.russian => format!("Открыть в браузере {name}?"),
                    Some(name) => format!("Open the link in {name}?"),
                    None => words
                        .pick(
                            "Открыть ссылку в браузере?",
                            "Open the link in the browser?",
                        )
                        .into(),
                };
                let cancel = leave(words.pick("Отмена", "Cancel"));
                (title, address.to_string(), pair(cancel, open))
            }
            None => {
                let what = words.pick(
                    "Установите браузер или откройте этот адрес на другом устройстве:",
                    "Install a browser, or open this address on another device:",
                );
                let button = leave(words.pick("Понятно", "OK"));
                (
                    words.pick("Браузер не найден", "No browser found").into(),
                    format!("{what} {address}"),
                    div().px(px(16.)).child(button),
                )
            }
        };
        let shade = shade(come).on_click(cx.listener(|this, _, _, cx| {
            this.link = None;
            cx.notify();
        }));
        let panel = from_below(0.)
            .child(question(title, Some(text.into())))
            .child(buttons);
        over(shade, panel, come)
    }
}
