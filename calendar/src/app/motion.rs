//! What a finger moves on the main screen, and how it comes to rest: the
//! strip of dates, the day, the month, and the sheet that is pulled down.

use std::time::{Duration, Instant};

use gpui::{Context, ScrollEvent, ScrollSource, TouchPhase, Window, point, px};

use super::{Calendar, PULL};
use crate::data::dates::*;

const SETTLE: f32 = 0.3;
/// From one date on the strip to the next.
pub const PITCH: f32 = 62.;

/// How far something stands from its place, in steps of its own. It always
/// runs back to 0: a step taken moves the place and the lean together.
#[derive(Default)]
pub struct Slide {
    lean: f32,
    run: Option<(Instant, f32)>,
}

impl Slide {
    pub fn lean(&self) -> f32 {
        self.lean
    }

    pub fn moving(&self) -> bool {
        self.run.is_some()
    }

    fn step(&mut self, steps: f32) {
        self.lean -= steps;
    }

    fn settle(&mut self, at_once: bool) {
        self.run = (!at_once && self.lean != 0.).then(|| (Instant::now(), self.lean));
        if at_once {
            self.lean = 0.;
        }
    }

    /// Goes on to where it is in this frame.
    pub fn advance(&mut self, window: &Window) {
        if let Some((since, from)) = self.run {
            let t = (since.elapsed().as_secs_f32() / SETTLE).min(1.);
            self.lean = from * (1. - t).powi(3);
            if t < 1. {
                window.request_animation_frame();
            } else {
                (self.run, self.lean) = (None, 0.);
            }
        }
    }
}

/// Seconds one swing of the spring under a panel takes, and how soon it is
/// calmed: at 1 it would not go past its place at all.
const SWING: f32 = 0.42;
const CALM: f32 = 0.8;
/// By now what is left of it is less than a point.
const RISE: f32 = 0.6;

/// How a panel comes up, as on a spring.
#[derive(Default)]
pub struct Rise {
    since: Option<Instant>,
    up: bool,
}

impl Rise {
    pub fn start(&mut self, at_once: bool) {
        self.since = (!at_once).then(Instant::now);
    }

    /// Starts when something comes that was not there a frame ago.
    pub fn show(&mut self, up: bool, at_once: bool) {
        if up != self.up {
            self.start(at_once || !up);
        }
        self.up = up;
    }

    pub fn moving(&self) -> bool {
        self.since.is_some()
    }

    /// How far it has come: from 0 to 1, and for a moment a little more.
    pub fn advance(&mut self, window: &Window) -> f32 {
        let Some(since) = self.since else {
            return 1.;
        };
        let t = since.elapsed().as_secs_f32();
        if t >= RISE {
            self.since = None;
            return 1.;
        }
        window.request_animation_frame();
        spring(t)
    }
}

fn spring(t: f32) -> f32 {
    let pull = std::f32::consts::TAU / SWING;
    let (fade, turn) = (CALM * pull, pull * (1. - CALM * CALM).sqrt());
    1. - (-fade * t).exp() * ((turn * t).cos() + fade / turn * (turn * t).sin())
}

/// Where a finger came down.
#[derive(Clone, Copy, PartialEq)]
pub enum Zone {
    Strip,
    Grid,
    /// The sheet's handle and title.
    Title,
    /// The events, which scroll themselves.
    Events,
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Strip,
    Day,
    Grid,
    Pull,
    /// Not ours.
    Pass,
}

/// One movement of the finger.
#[derive(Default)]
pub struct Pan {
    act: Option<Act>,
    travel: (f32, f32),
    /// It has done what it was for; the rest of it is let go.
    done: bool,
    seen: Option<Instant>,
}

impl Pan {
    pub fn pulls(&self) -> bool {
        self.act == Some(Act::Pull) && !self.done
    }
}

impl Calendar {
    /// How far the sheet is pulled down, from 0 to 1.
    pub fn openness(&self) -> f32 {
        (self.wide as i32 as f32 + self.pull.lean()).clamp(0., 1.)
    }

    pub fn set_wide(&mut self, wide: bool, cx: &mut Context<Self>) {
        let from = self.openness();
        self.wide = wide;
        self.pull.lean = from - wide as i32 as f32;
        self.pull.settle(self.still);
        if wide {
            self.month = month_number(from_number(self.day));
        }
        self.years = false;
        cx.notify();
    }

    /// Shows another day, sliding there when it is the next one.
    pub fn go_to(&mut self, day: i32, cx: &mut Context<Self>) {
        let steps = day - self.day;
        self.choose(day);
        if steps.abs() == 1 {
            self.page.lean = -steps as f32;
            self.page.settle(self.still);
        } else if steps != 0 {
            self.strip.lean = -steps.clamp(-5, 5) as f32;
            self.strip.settle(self.still);
        }
        cx.notify();
    }

    fn choose(&mut self, day: i32) {
        self.day = day;
        self.month = month_number(from_number(day));
    }

    pub fn panned(&mut self, zone: Zone, event: &ScrollEvent, width: f32, cx: &mut Context<Self>) {
        let now = Instant::now();
        let pointer = event.source == ScrollSource::Pointer;
        let pause = |seen: Instant| now - seen > Duration::from_millis(150);
        if event.touch_phase == TouchPhase::Started || pointer && self.pan.seen.is_none_or(pause) {
            self.pan = Pan::default();
        }
        self.pan.seen = Some(now);
        let delta = event.delta.pixel_delta(px(20.));
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        let travel = (self.pan.travel.0 + dx, self.pan.travel.1 + dy);
        self.pan.travel = travel;
        if self.pan.act.is_none() && travel.0.abs().max(travel.1.abs()) > 8. {
            let act = self.meaning(zone, travel);
            self.pan.act = Some(act);
            // Takes over what was still on its way.
            match act {
                Act::Day => self.page = Slide::default(),
                Act::Grid => self.grid = Slide::default(),
                _ => {}
            }
        }
        let Some(act) = self.pan.act.filter(|act| *act != Act::Pass) else {
            return;
        };
        cx.stop_propagation();
        if self.pan.done {
            return;
        }
        match act {
            Act::Strip => {
                self.strip.run = None;
                self.strip.lean -= dx / PITCH;
                let steps = self.strip.lean.round();
                self.strip.step(steps);
                self.choose(self.day + steps as i32);
            }
            Act::Day | Act::Grid => {
                let slide = if act == Act::Day {
                    &mut self.page
                } else {
                    &mut self.grid
                };
                slide.lean -= dx / width;
                if slide.lean.abs() > 0.45 {
                    self.release(cx);
                }
            }
            Act::Pull => {
                self.pull.run = None;
                let open = (self.openness() + dy / PULL).clamp(0., 1.);
                self.pull.lean = open - self.wide as i32 as f32;
            }
            Act::Pass => {}
        }
        if matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            self.release(cx);
        } else if pointer {
            // A wheel does not say when it stops.
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(130))
                    .await;
                this.update(cx, |this, cx| {
                    if this.pan.seen == Some(now) {
                        this.release(cx);
                    }
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    fn meaning(&self, zone: Zone, (x, y): (f32, f32)) -> Act {
        if x.abs() > y.abs() * 1.2 {
            return match zone {
                Zone::Strip => Act::Strip,
                Zone::Grid => Act::Grid,
                Zone::Title | Zone::Events => Act::Day,
            };
        }
        let at_top = self.events_scroll().offset().y >= px(-0.5);
        match zone {
            // A list that is at its top hands a pull down on to the sheet.
            Zone::Events if self.wide || y < 0. || !at_top => Act::Pass,
            _ => Act::Pull,
        }
    }

    /// The finger is gone, or the page has come far enough by itself.
    fn release(&mut self, cx: &mut Context<Self>) {
        if self.pan.done {
            return;
        }
        let act = self.pan.act;
        self.pan.done = act != Some(Act::Strip);
        match act {
            Some(Act::Strip) => self.strip.settle(self.still),
            Some(Act::Day) => {
                let steps = turned(self.page.lean);
                self.page.step(steps);
                self.choose(self.day + steps as i32);
                self.page.settle(self.still);
            }
            Some(Act::Grid) => {
                let steps = turned(self.grid.lean);
                self.grid.step(steps);
                self.month += steps as i32 * if self.years { 12 } else { 1 };
                self.grid.settle(self.still);
            }
            Some(Act::Pull) => {
                let far = self.pan.travel.1;
                let wide = match far.abs() > PULL * 0.15 {
                    true => far > 0.,
                    false => self.openness() > 0.5,
                };
                self.set_wide(wide, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    pub fn events_scroll(&self) -> gpui::ScrollHandle {
        let mut all = self.scrolls.borrow_mut();
        // Only the days beside this one can be on screen with it.
        all.retain(|day, _| (day - self.day).abs() < 2);
        all.entry(self.day).or_default().clone()
    }

    pub fn rewind(&self) {
        self.events_scroll().set_offset(point(px(0.), px(0.)));
    }
}

fn turned(lean: f32) -> f32 {
    if lean.abs() > 0.2 { lean.signum() } else { 0. }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_goes_a_little_too_far_and_rests_in_its_place() {
        let way: Vec<_> = (0..=60).map(|i| spring(RISE * i as f32 / 60.)).collect();
        assert!(way[0].abs() < 1e-3);
        let most = way.iter().copied().fold(0., f32::max);
        assert!((1.005..1.03).contains(&most), "{most}");
        // On a screen 900 points tall the end is not a jump.
        assert!((way[60] - 1.).abs() * 900. < 1., "{}", way[60]);
    }
}
