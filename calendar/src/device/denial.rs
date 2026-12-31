//! What Denial's own settings say, where it runs.

use std::path::PathBuf;
use std::{env, fs};

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Denial {
    /// It is set to English, whatever the locale is.
    pub english: bool,
    pub twelve: Option<bool>,
    /// How strong things vibrate: 1 is usual, 0 is not at all.
    pub vibration: f64,
    pub silent: bool,
}

impl Denial {
    /// Denial publishes them whole in the runtime folder.
    pub fn read() -> Self {
        let folder = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
        let text = folder.and_then(|dir| fs::read_to_string(dir.join("denial/settings.json")).ok());
        Self::parse(&text.unwrap_or_default())
    }

    pub(crate) fn parse(text: &str) -> Self {
        let all: Value = serde_json::from_str(text).unwrap_or_default();
        let (sound, place) = (&all["sound"], &all["localization"]);
        let vibration = match sound["vibration"].as_bool() {
            Some(false) => 0.,
            _ => sound["vibrationStrength"].as_f64().unwrap_or(1.),
        };
        Denial {
            english: place["locale"].as_str().is_some_and(|l| l != "system"),
            twelve: place["twentyFourHourClock"].as_bool().map(|full| !full),
            vibration: vibration.clamp(0., 2.),
            silent: sound["silent"].as_bool().unwrap_or(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_what_is_there() {
        let nothing = Denial::parse("");
        assert_eq!((nothing.english, nothing.twelve), (false, None));
        assert_eq!((nothing.vibration, nothing.silent), (1., false));
        let set = Denial::parse(
            r#"{"localization": {"locale": "english", "twentyFourHourClock": false},
                "sound": {"silent": true, "vibration": false, "vibrationStrength": 1.5}}"#,
        );
        assert_eq!((set.english, set.twelve), (true, Some(true)));
        assert_eq!((set.vibration, set.silent), (0., true));
    }
}
