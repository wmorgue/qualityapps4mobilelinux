//! Turns an imaginary dial, to feel and hear its clicks without the app:
//! `cargo run --example feel`

use std::thread::sleep;
use std::time::Duration;

use calendar::device::denial::Denial;
use calendar::device::feel::{Click, Feel};
use calendar::device::prefs::Prefs;

fn main() {
    let feel = Feel::new(&Prefs::default(), &Denial::read(), false);
    feel.wake();
    sleep(Duration::from_millis(500));
    // Slowly over two hours, then faster and faster.
    for i in 1..=60 {
        let click = if i % 12 == 0 {
            Click::Firm
        } else {
            Click::Light
        };
        feel.click(click);
        sleep(Duration::from_millis(if i < 24 {
            140
        } else {
            200 - 2 * i
        }));
    }
    // And through two weeks.
    sleep(Duration::from_millis(500));
    for _ in 0..14 {
        feel.click(Click::Firm);
        sleep(Duration::from_millis(160));
    }
    sleep(Duration::from_millis(300));
}
