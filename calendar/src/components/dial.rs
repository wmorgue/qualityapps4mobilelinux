//! A scale that is turned sideways under a mark in the middle, by a finger,
//! the mouse or a wheel. It says how it was turned; where it stands is kept
//! by whoever shows it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, DispatchPhase, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    ScrollEvent, SharedString, TouchPhase, Window, canvas, div, prelude::*, px,
};

use super::look::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    /// By so many units of the scale.
    By(f64),
    /// A tap on a mark that far from the middle, to be run to.
    To(f64),
    /// Let go.
    Over,
}

/// The mouse's hold on a dial: where it was last and whether it has moved.
/// Kept from one frame to the next by whoever shows the dial.
#[derive(Clone, Default)]
pub struct Grip(Rc<Cell<Option<(f32, bool)>>>);

impl Grip {
    pub fn held(&self) -> bool {
        self.0.get().is_some()
    }
}

/// A day as the scale of days shows it.
pub struct DayMark {
    pub number: SharedString,
    pub name: SharedString,
    pub strong: bool,
}

#[derive(Clone)]
pub enum Scale {
    /// Minutes, with a mark at each fifth.
    Hours { twelve: bool },
    /// Days, each with a number and a name.
    Days(Rc<dyn Fn(i64) -> DayMark>),
}

impl Scale {
    /// Points to one unit.
    fn unit(&self) -> f32 {
        match self {
            Scale::Hours { .. } => 1.9,
            Scale::Days(_) => 52.,
        }
    }
}

type OnTurn = Rc<dyn Fn(Turn, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Dial {
    pub id: &'static str,
    pub scale: Scale,
    /// Where it stands, in units.
    pub at: f64,
    pub color: u32,
    /// Something lies over it.
    pub covered: bool,
    pub grip: Grip,
    pub on_turn: OnTurn,
}

impl RenderOnce for Dial {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Dial { id, scale, at, .. } = self;
        let unit = scale.unit();
        let scrolled = self.on_turn.clone();
        let face = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                match &scale {
                    Scale::Hours { twelve } => hours(at, *twelve, self.color, bounds, window, cx),
                    Scale::Days(day) => days(at, day.as_ref(), self.color, bounds, window, cx),
                }
                if !self.covered {
                    listen(self.on_turn, self.grip, unit, bounds, window);
                }
            },
        );
        div()
            .id(id)
            .debug_selector(|| id.into())
            .mt(px(10.))
            .h(px(70.))
            .w_full()
            .cursor_ew_resize()
            .on_scroll(move |event: &ScrollEvent, window, cx| {
                let delta = event.delta.pixel_delta(px(20.));
                if delta.x.abs() > delta.y.abs() {
                    let by = -(f32::from(delta.x) / unit) as f64;
                    scrolled(Turn::By(by), window, cx);
                }
                if matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                    scrolled(Turn::Over, window, cx);
                }
            })
            .child(face.size_full())
    }
}

/// How strong a mark is: they fade towards both ends, as on the round of a
/// drum.
fn fade(x: f32, bounds: &Bounds<Pixels>) -> f32 {
    let half = f32::from(bounds.size.width) / 2.;
    let from_middle = (x - f32::from(bounds.center().x)) / half;
    (1. - from_middle.powi(2)).max(0.)
}

fn hours(
    at: f64,
    twelve: bool,
    color: u32,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let unit = Scale::Hours { twelve }.unit();
    let (middle, y) = (f32::from(bounds.center().x), f32::from(bounds.top()));
    let reach = (f32::from(bounds.size.width) / 2. / unit) as i64 + 10;
    let first = (at as i64 - reach).div_euclid(5) * 5;
    for minute in (first..at as i64 + reach).step_by(5) {
        let x = middle + (minute as f64 - at) as f32 * unit;
        let ink = c(INK).opacity(fade(x, &bounds));
        let hour = minute.rem_euclid(1440) / 60;
        let (tall, strong) = match minute.rem_euclid(60) {
            0 => (18., 0.9),
            15 | 30 | 45 => (12., 0.5),
            _ => (6., 0.3),
        };
        block(window, x - 0.5, y + 14., 1., tall, ink.opacity(strong));
        if minute.rem_euclid(60) == 0 {
            let text = match twelve {
                true => ((hour + 11) % 12 + 1).to_string(),
                false => format!("{hour:02}"),
            };
            label(window, cx, text, (x, y + 40.), 14., REGULAR, ink);
        }
    }
    block(window, middle - 1.5, y + 6., 3., 30., c(color));
}

fn days(
    at: f64,
    day: &dyn Fn(i64) -> DayMark,
    color: u32,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let unit = 52.;
    let (middle, y) = (f32::from(bounds.center().x), f32::from(bounds.top()));
    let near = at.round() as i64;
    let reach = (f32::from(bounds.size.width) / 2. / unit) as i64 + 1;
    for n in near - reach..=near + reach {
        let x = middle + (n as f64 - at) as f32 * unit;
        let mark = day(n);
        let ink = c(if n == near || mark.strong { INK } else { SOFT });
        let ink = ink.opacity(fade(x, &bounds));
        label(window, cx, mark.number, (x, y + 16.), 17., MEDIUM, ink);
        label(window, cx, mark.name, (x, y + 38.), 13., REGULAR, ink);
    }
    block(window, middle - 9., y + 60., 18., 3., c(color));
}

/// Lets the mouse drag the dial, and a tap on a mark bring it to the middle.
fn listen(
    on_turn: OnTurn,
    Grip(grip): Grip,
    unit: f32,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let middle = f32::from(bounds.center().x);
    let seen = window.content_mask().bounds.intersect(&bounds);
    let hold = grip.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, _, _| {
        if phase == DispatchPhase::Bubble
            && event.button == MouseButton::Left
            && seen.contains(&event.position)
        {
            hold.set(Some((event.position.x.into(), false)));
        }
    });
    let (hold, turn) = (grip.clone(), on_turn.clone());
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        let Some((from, moved)) = hold.get().filter(|_| phase == DispatchPhase::Bubble) else {
            return;
        };
        let x = f32::from(event.position.x);
        if moved || (x - from).abs() > 3. {
            hold.set(Some((x, true)));
            turn(Turn::By(((from - x) / unit) as f64), window, cx);
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let Some((_, moved)) = grip.take() else {
            return;
        };
        if !moved {
            let to = (f32::from(event.position.x) - middle) / unit;
            on_turn(Turn::To(to as f64), window, cx);
        }
        on_turn(Turn::Over, window, cx);
    });
}
