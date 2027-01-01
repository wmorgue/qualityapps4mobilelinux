//! The machine around the app: Denial's settings and the app's own, the
//! motor and the speaker.

pub mod browser;
pub mod denial;
pub mod feel;
pub mod icon;
#[cfg(target_os = "linux")]
mod motor;
pub mod prefs;
mod sound;
