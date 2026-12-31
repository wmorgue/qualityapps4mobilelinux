//! The look: near black, one sans, and colour only where a calendar speaks.

use gpui::{
    App, Bounds, FontFeatureTag, FontFeatures, FontWeight, Hsla, SharedString, TextAlign, TextRun,
    Window, fill, font, point, px, rgb, size,
};

pub const FONT: &str = "Inter";
pub const LIGHT: FontWeight = FontWeight(300.);
pub const REGULAR: FontWeight = FontWeight(400.);
pub const MEDIUM: FontWeight = FontWeight(500.);

/// Behind the dates, and the round wells in it.
pub const BASE: u32 = 0x0A0A0A;
pub const WELL: u32 = 0x000000;
/// The sheet the day is on, and what is pressed on it.
pub const SHEET: u32 = 0x121212;
pub const RAISED: u32 = 0x202020;
pub const HAIR: u32 = 0x2A2A2A;
pub const INK: u32 = 0xF5F5F5;
pub const SOFT: u32 = 0x8C8C8C;
pub const DANGER: u32 = 0xFF6F61;

pub const VIOLET: u32 = 0x7A6CF5;
pub const BLUE: u32 = 0x4F9DF7;
pub const ORANGE: u32 = 0xF78C54;
pub const GREEN: u32 = 0x4FC38A;
pub const PINK: u32 = 0xEC6EAD;
pub const YELLOW: u32 = 0xE6C04B;
/// What a calendar can be given.
pub const PALETTE: [u32; 6] = [BLUE, ORANGE, VIOLET, GREEN, PINK, YELLOW];

/// The colour written as `#123456`, with or without the `#`.
pub fn read_hex(text: &str) -> Option<u32> {
    let text = text.trim();
    let digits = text.strip_prefix('#').unwrap_or(text);
    let valid = digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit());
    valid
        .then(|| u32::from_str_radix(digits, 16).ok())
        .flatten()
}

pub fn c(color: u32) -> Hsla {
    rgb(color).into()
}

const ROUND_A: FontFeatureTag = FontFeatureTag::expect_valid(*b"cv11");

/// Inter's round "a", and a zero that is not an "o".
pub fn features() -> FontFeatures {
    const ZERO: FontFeatureTag = FontFeatureTag::expect_valid(*b"zero");
    FontFeatures::new([(ROUND_A, 1), (ZERO, 1)])
}

/// The same for large figures, where the crossed zero would shout.
pub fn large_features() -> FontFeatures {
    FontFeatures::new([(ROUND_A, 1)])
}

pub fn block(window: &mut Window, x: f32, y: f32, w: f32, h: f32, color: Hsla) {
    let bounds = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
    window.paint_quad(fill(bounds, color).corner_radii(px(w.min(h) / 2.)));
}

/// One line of text whose top middle is `at`.
pub fn label(
    window: &mut Window,
    cx: &mut App,
    text: impl Into<SharedString>,
    at: (f32, f32),
    size: f32,
    weight: FontWeight,
    color: Hsla,
) {
    let text = text.into();
    let mut face = font(FONT);
    face.weight = weight;
    face.features = features();
    let run = TextRun {
        len: text.len(),
        font: face,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text, px(size), &[run], None);
    let origin = point(px(at.0) - line.width() / 2., px(at.1));
    line.paint(origin, px(size * 1.25), TextAlign::Left, None, window, cx)
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast of two colours.
    fn contrast(a: u32, b: u32) -> f32 {
        let light = |color: u32| {
            let part = |shift: u32| {
                let v = ((color >> shift) & 0xFF) as f32 / 255.;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0) + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn only_real_colours_are_read() {
        for (text, color) in [
            ("#123456", Some(0x123456)),
            ("abCDef", Some(0xABCDEF)),
            (" #000000 ", Some(0)),
            ("", None),
            ("#", None),
            ("#12345", None),
            ("#1234567", None),
            ("##12345", None),
            ("#12345G", None),
            ("+12345", None),
            ("#абв", None),
        ] {
            assert_eq!(read_hex(text), color, "{text:?}");
        }
    }

    #[test]
    fn everything_reads_on_black() {
        for behind in [BASE, WELL, SHEET, RAISED] {
            for text in [INK, SOFT, DANGER] {
                let found = contrast(behind, text);
                assert!(found >= 4.5, "{text:06X} on {behind:06X}: {found}");
            }
            for mark in PALETTE {
                assert!(contrast(behind, mark) >= 3.);
            }
        }
    }
}
