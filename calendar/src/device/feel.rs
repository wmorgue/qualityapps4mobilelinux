//! What a dial gives back to the finger: a short push of the motor and a
//! soft click with it, as from the wheel of a safe.

use std::cell::Cell;
use std::time::{Duration, Instant};

use super::denial::Denial;
use super::prefs::Prefs;
use super::sound::Sound;

/// Clicks that come closer than this melt into a buzz.
const APART: Duration = Duration::from_millis(28);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Click {
    /// From one small mark to the next.
    Light,
    /// Over an hour.
    Firm,
    /// On to another day.
    Day,
}

pub struct Feel {
    vibration: f64,
    clicks: bool,
    last: Cell<Option<Instant>>,
    /// How many there were, for tests.
    pub count: Cell<usize>,
    #[cfg(target_os = "linux")]
    motor: super::motor::Motor,
    sound: Sound,
    mute: bool,
}

impl Feel {
    /// `mute` only counts: for tests.
    pub fn new(prefs: &Prefs, denial: &Denial, mute: bool) -> Self {
        let mut feel = Feel {
            vibration: 0.,
            clicks: false,
            last: Cell::default(),
            count: Cell::default(),
            #[cfg(target_os = "linux")]
            motor: Default::default(),
            sound: Sound::default(),
            mute,
        };
        feel.follow(prefs, denial);
        feel
    }

    /// The app's own switches, within what Denial allows.
    pub fn follow(&mut self, prefs: &Prefs, denial: &Denial) {
        self.vibration = if prefs.vibration {
            denial.vibration
        } else {
            0.
        };
        self.clicks = prefs.clicks && !denial.silent;
    }

    /// A dial has come on screen: what it needs gets ready, so that the
    /// first click is not late.
    pub fn wake(&self) {
        if self.mute {
            return;
        }
        #[cfg(target_os = "linux")]
        if self.vibration > 0. {
            self.motor.wake();
        }
        if self.clicks {
            self.sound.wake();
        }
    }

    pub fn click(&self, click: Click) {
        let now = Instant::now();
        self.count.set(self.count.get() + 1);
        if self.mute || self.last.get().is_some_and(|last| now - last < APART) {
            return;
        }
        self.last.set(Some(now));
        #[cfg(target_os = "linux")]
        if self.vibration > 0. {
            let (length, strength) = match click {
                Click::Light => (8, 0.16),
                Click::Firm | Click::Day => (11, 0.28),
            };
            self.motor.push(length, strength * self.vibration);
        }
        if self.clicks {
            self.sound.play(click);
        }
    }
}
