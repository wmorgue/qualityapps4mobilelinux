//! The day on the app's icon. Denial keeps a picture by its name, so there
//! is one for each day of the month, and what changes is the name in the
//! desktop entry, which the launcher watches.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

const ICON: &str = "notboring.Calendar";

fn data() -> PathBuf {
    let set = env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let home = || PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/share");
    set.filter(|path| path.is_absolute()).unwrap_or_else(home)
}

/// Puts `day` of the month on the icon, where the app is installed.
pub fn show_day(day: i8) {
    if let Err(error) = show_in(&data(), day) {
        eprintln!("calendar: icon: {error}");
    }
}

fn show_in(data: &Path, day: i8) -> io::Result<()> {
    let entry = data.join(format!("applications/{ICON}.desktop"));
    let icon = data.join(format!("icons/hicolor/scalable/apps/{ICON}-{day}.svg"));
    if !entry.exists() || !icon.exists() {
        return Ok(());
    }
    let Some(text) = with_day(&fs::read_to_string(&entry)?, day) else {
        return Ok(());
    };
    let new = entry.with_extension("new");
    fs::write(&new, text)?;
    fs::rename(new, entry)
}

/// The entry with the icon of `day`; none if that is what it has.
fn with_day(entry: &str, day: i8) -> Option<String> {
    let old = entry
        .lines()
        .find(|line| line.starts_with(&format!("Icon={ICON}")))?;
    let new = format!("Icon={ICON}-{day}");
    (old != new).then(|| entry.replacen(old, &new, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_follows_the_day() {
        let entry = "[Desktop Entry]\nExec=a\nIcon=notboring.Calendar\nCategories=Office;\n";
        let first = with_day(entry, 1).unwrap();
        assert_eq!(first, entry.replace("Calendar\nC", "Calendar-1\nC"));
        assert_eq!(with_day(&first, 1), None);
        let later = with_day(&first, 12).unwrap();
        assert!(later.contains("\nIcon=notboring.Calendar-12\n"));
        assert!(with_day(&later, 1).unwrap().contains("Calendar-1\n"));
        assert_eq!(with_day("Icon=other\n", 1), None);
    }

    #[test]
    fn nothing_changes_where_the_icons_are_not() {
        let data = env::temp_dir().join(format!("notboring-icon-{}", std::process::id()));
        let entry = data.join("applications/notboring.Calendar.desktop");
        let icons = data.join("icons/hicolor/scalable/apps");
        fs::create_dir_all(entry.parent().unwrap()).unwrap();
        fs::create_dir_all(&icons).unwrap();
        fs::write(&entry, "Icon=notboring.Calendar\n").unwrap();
        fs::write(icons.join("notboring.Calendar-7.svg"), "").unwrap();
        show_in(&data, 8).unwrap();
        assert_eq!(
            fs::read_to_string(&entry).unwrap(),
            "Icon=notboring.Calendar\n"
        );
        show_in(&data, 7).unwrap();
        assert_eq!(
            fs::read_to_string(&entry).unwrap(),
            "Icon=notboring.Calendar-7\n"
        );
        fs::remove_dir_all(data).unwrap();
    }
}
