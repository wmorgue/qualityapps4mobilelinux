//! Which browser a link would open in. Denial has no call for this, so the
//! files every Linux desktop keeps about it are read here.

#[cfg(any(test, target_os = "linux"))]
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const LINK: &str = "x-scheme-handler/https";

#[derive(Clone, Debug, PartialEq)]
pub struct Browser {
    /// What it is called, where the system says so.
    pub name: Option<String>,
}

/// The browser links open in; none if nothing here can open them.
#[cfg(target_os = "linux")]
pub fn find() -> Option<Browser> {
    let folders = |own: &str, usual: &str, shared: &str, usually: &str| {
        let home = PathBuf::from(env::var_os("HOME").unwrap_or_default());
        let own = env::var_os(own).map_or(home.join(usual), PathBuf::from);
        let shared = env::var_os(shared).unwrap_or_else(|| usually.into());
        let mut all = vec![own];
        all.extend(env::split_paths(&shared));
        all
    };
    find_in(
        &folders("XDG_CONFIG_HOME", ".config", "XDG_CONFIG_DIRS", "/etc/xdg"),
        &folders(
            "XDG_DATA_HOME",
            ".local/share",
            "XDG_DATA_DIRS",
            "/usr/local/share:/usr/share",
        ),
        &env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect::<Vec<_>>(),
    )
}

/// A Mac always has one.
#[cfg(not(target_os = "linux"))]
pub fn find() -> Option<Browser> {
    Some(Browser { name: None })
}

/// What someone chose comes first, then whatever says it opens links.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn find_in(config: &[PathBuf], data: &[PathBuf], programs: &[PathBuf]) -> Option<Browser> {
    let apps: Vec<_> = data.iter().map(|dir| dir.join("applications")).collect();
    let chosen = config.iter().chain(&apps);
    let chosen = chosen.map(|dir| (dir.join("mimeapps.list"), "Default Applications"));
    let able = apps.iter();
    let able = able.map(|dir| (dir.join("mimeinfo.cache"), "MIME Cache"));
    let entries = chosen.chain(able).filter_map(|(file, group)| {
        let text = fs::read_to_string(file).ok()?;
        Some(value(&text, group, LINK)?.to_string())
    });
    let entries: Vec<_> = entries.collect();
    let mut entries = entries.iter().flat_map(|all| all.split(';'));
    entries.find_map(|entry| {
        let entry = entry.trim();
        if entry.is_empty() {
            return None;
        }
        // The first file of that name hides those further down.
        let text = apps
            .iter()
            .find_map(|dir| fs::read_to_string(dir.join(entry)).ok())?;
        let get = |key| value(&text, "Desktop Entry", key);
        let program = get("TryExec").or(get("Exec"))?;
        let program = program.split_whitespace().next()?.trim_matches('"');
        let there = match Path::new(program).is_absolute() {
            true => Path::new(program).exists(),
            false => programs.iter().any(|dir| dir.join(program).exists()),
        };
        (there && get("Hidden") != Some("true")).then(|| Browser {
            name: get("Name").map(String::from),
        })
    })
}

/// What `key` is in one `[group]` of such a file.
fn value<'a>(text: &'a str, group: &str, key: &str) -> Option<&'a str> {
    let mut lines = text.lines().map(str::trim);
    lines.find(|line| {
        let name = line.strip_prefix('[').and_then(|l| l.strip_suffix(']'));
        name == Some(group)
    })?;
    let mut inside = lines.take_while(|line| !line.starts_with('['));
    inside.find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == key).then_some(value.trim())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_can_open_a_link() {
        let root = env::temp_dir().join(format!("notboring-browser-{}", std::process::id()));
        let (config, data, bin) = (root.join("config"), root.join("data"), root.join("bin"));
        let apps = data.join("applications");
        for dir in [&config, &apps, &bin] {
            fs::create_dir_all(dir).unwrap();
        }
        let one = std::slice::from_ref::<PathBuf>;
        let find = || {
            let found = find_in(one(&config), one(&data), one(&bin));
            found.map(|browser| browser.name.unwrap())
        };
        assert_eq!(find(), None, "nothing is there at all");

        let cache = "[MIME Cache]\ntext/html=c.desktop;\n\
                     x-scheme-handler/https=gone.desktop;a.desktop;b.desktop;\n";
        fs::write(apps.join("mimeinfo.cache"), cache).unwrap();
        assert_eq!(find(), None, "the cache is out of date");

        let entry = |name: &str, exec: &str| {
            let text = format!(
                "[Desktop Entry]\nName={name}\nExec={exec} %u\n\n\
                 [Desktop Action new]\nName=New window\n"
            );
            fs::write(apps.join(format!("{name}.desktop")), text).unwrap();
        };
        entry("a", "/nowhere/a");
        assert_eq!(find(), None, "the program itself is not there");
        fs::write(bin.join("b"), "").unwrap();
        entry("b", "b");
        assert_eq!(find().as_deref(), Some("b"));

        let program = bin.join("b");
        entry("chosen", program.to_str().unwrap());
        let list = "[Added Associations]\nx-scheme-handler/https=b.desktop\n\
                    [Default Applications]\nx-scheme-handler/https=chosen.desktop\n";
        fs::write(config.join("mimeapps.list"), list).unwrap();
        assert_eq!(find().as_deref(), Some("chosen"));
        fs::remove_dir_all(root).unwrap();
    }
}
