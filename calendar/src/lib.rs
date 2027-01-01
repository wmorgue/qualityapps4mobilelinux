//! Quality Calendar. The program is in `main.rs`; the rest is a library so
//! that `tests/screens.rs` can drive the real screens.

pub mod app;
pub mod components;
pub mod data;
pub mod device;
pub mod screens;
pub mod words;

use std::borrow::Cow;

use gpui::{App, AssetSource, SharedString};

use crate::components::look;
use crate::words::Words;

/// What the app is called where it is shown.
pub const NAME: &str = "Quality Calendar";
/// Where its source is.
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let (line, width) = match path {
            "plus.svg" => ("M10 3v14M3 10h14", 1.4),
            "chevron.svg" => ("M7 3l7 7-7 7", 2.),
            "updown.svg" => ("M6 8l4-4 4 4M6 12l4 4 4-4", 1.6),
            "check.svg" => ("M4 10.5l4 4 8-9", 1.8),
            "away.svg" => ("M5 15L15 5M7 5h8v8", 2.),
            _ => return Ok(None),
        };
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"><path d="{line}" fill="none" stroke="black" stroke-width="{width}"/></svg>"#
        );
        Ok(Some(Cow::Owned(svg.into_bytes())))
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
