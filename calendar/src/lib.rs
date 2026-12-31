//! NotBoring Calendar. The program is in `main.rs`; the rest is a library so
//! that `tests/screens.rs` can drive the real screens.

pub mod app;
pub mod dates;
pub mod dates_view;
pub mod day;
pub mod field;
pub mod ical;
pub mod look;
pub mod motion;
pub mod parts;
pub mod recur;
pub mod sheet;
pub mod store;
pub mod words;

use std::borrow::Cow;

use gpui::{App, AssetSource, SharedString};

use crate::words::Words;

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if path != "plus.svg" {
            return Ok(None);
        }
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"><path d="M10 3v14M3 10h14" fill="none" stroke="black" stroke-width="1.4"/></svg>"#;
        Ok(Some(Cow::Borrowed(svg.as_bytes())))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

pub fn set_up(cx: &mut App) {
    let inter = Cow::Borrowed(include_bytes!("../assets/Inter.ttf").as_slice());
    if let Err(error) = cx.text_system().add_fonts(vec![inter]) {
        eprintln!("calendar: font: {error}");
    }
    app::bind_keys(cx);
}

/// The calendars a first start makes.
pub fn first_calendars(words: Words) -> [(&'static str, u32); 3] {
    [
        (words.pick("Личное", "Personal"), look::BLUE),
        (words.pick("Работа", "Work"), look::ORANGE),
        (words.pick("Распорядок", "Routine"), look::VIOLET),
    ]
}
