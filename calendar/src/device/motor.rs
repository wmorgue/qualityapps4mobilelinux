//! The phone's motor, through Phonewave's `hapticd` on the system bus. Where
//! there is none nothing happens.

use std::cell::OnceCell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, connection::Builder};

const RETRY: Duration = Duration::from_secs(10);
/// A push that waited longer than this has lost its mark.
const LATE: Duration = Duration::from_millis(80);

struct Push {
    length: u32,
    strength: f64,
    at: Instant,
}

/// Its thread starts with the first use.
#[derive(Default)]
pub struct Motor(OnceCell<Sender<Option<Push>>>);

impl Motor {
    fn send(&self, push: Option<Push>) {
        let sender = self.0.get_or_init(|| {
            let (sender, pushes) = channel();
            let thread = thread::Builder::new().name("motor".into());
            thread.spawn(move || run(pushes)).ok();
            sender
        });
        sender.send(push).ok();
    }

    /// Connects, so that the first push does not wait for it.
    pub fn wake(&self) {
        self.send(None);
    }

    /// `length` in milliseconds.
    pub fn push(&self, length: u32, strength: f64) {
        self.send(Some(Push {
            length,
            strength: strength.clamp(0., 1.),
            at: Instant::now(),
        }));
    }
}

fn connect() -> zbus::Result<Connection> {
    Builder::system()?
        .method_timeout(Duration::from_secs(1))
        .build()
}

fn run(pushes: Receiver<Option<Push>>) {
    let mut bus: Option<Connection> = None;
    let mut failed: Option<Instant> = None;
    for push in pushes {
        if failed.is_some_and(|at| at.elapsed() < RETRY) {
            continue;
        }
        if bus.is_none() {
            bus = connect().ok();
        }
        let push = push.filter(|push| push.at.elapsed() < LATE);
        let done = match (&bus, push) {
            (None, _) => false,
            (_, None) => true,
            (Some(bus), Some(push)) => bus
                .call_method(
                    Some("org.hapticd"),
                    "/org/hapticd/Haptics",
                    Some("org.hapticd.Haptics1"),
                    "Vibrate",
                    // The device with no name is the phone's own.
                    &("", push.length, push.strength),
                )
                .is_ok(),
        };
        failed = (!done).then(Instant::now);
        if !done {
            bus = None;
        }
    }
}
