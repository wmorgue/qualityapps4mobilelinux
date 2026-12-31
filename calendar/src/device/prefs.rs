//! What is set on the page of settings, kept in `notboring/calendar.json`
//! in the config folder. What is not set follows the system.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Language {
    English,
    Russian,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub language: Option<Language>,
    /// 0 is Monday.
    pub week_start: Option<i32>,
    pub twelve: Option<bool>,
    pub vibration: bool,
    pub clicks: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            language: None,
            week_start: None,
            twelve: None,
            vibration: true,
            clicks: true,
        }
    }
}

/// `$NOTBORING_CONFIG`, or the usual config folder.
pub fn default_file() -> PathBuf {
    if let Some(path) = env::var_os("NOTBORING_CONFIG") {
        return path.into();
    }
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute());
    let home = || PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config");
    config.unwrap_or_else(home).join("notboring/calendar.json")
}

impl Prefs {
    pub fn load(file: &Path) -> Self {
        Self::parse(&fs::read_to_string(file).unwrap_or_default())
    }

    fn parse(text: &str) -> Self {
        let all: Value = serde_json::from_str(text).unwrap_or_default();
        Prefs {
            language: match all["language"].as_str() {
                Some("en") => Some(Language::English),
                Some("ru") => Some(Language::Russian),
                _ => None,
            },
            week_start: match all["week_start"].as_str() {
                Some("monday") => Some(0),
                Some("sunday") => Some(6),
                _ => None,
            },
            twelve: all["twelve_hours"].as_bool(),
            vibration: all["vibration"].as_bool().unwrap_or(true),
            clicks: all["clicks"].as_bool().unwrap_or(true),
        }
    }

    fn write(&self) -> String {
        let language = self.language.map(|language| match language {
            Language::English => "en",
            Language::Russian => "ru",
        });
        let week_start = self.week_start.map(|day| match day {
            0 => "monday",
            _ => "sunday",
        });
        let all = json!({
            "language": language,
            "week_start": week_start,
            "twelve_hours": self.twelve,
            "vibration": self.vibration,
            "clicks": self.clicks,
        });
        format!("{all:#}\n")
    }

    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        // Beside it first, so that a file half written never takes its place.
        let new = file.with_extension("new");
        fs::write(&new, self.write())?;
        fs::rename(new, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_wrote() {
        let set = Prefs {
            language: Some(Language::Russian),
            week_start: Some(6),
            twelve: Some(true),
            vibration: false,
            clicks: true,
        };
        for prefs in [Prefs::default(), set] {
            assert_eq!(Prefs::parse(&prefs.write()), prefs);
        }
        assert_eq!(Prefs::parse("not json"), Prefs::default());
    }
}
