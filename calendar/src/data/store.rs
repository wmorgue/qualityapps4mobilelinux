//! The calendars on disk, a folder each with one `.ics` file per event: the
//! "vdir" layout that vdirsyncer and khal use, so that what is written here
//! can be synchronised with a CalDAV server by a program made for it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::{env, fs, io};

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

use crate::data::dates::*;
use crate::data::ical::{self, Component, Prop};
use crate::data::recur::{Freq, Rule};

pub struct Calendar {
    pub path: PathBuf,
    pub name: String,
    /// Someone gave it this name; it is not one the app came with.
    pub named: bool,
    pub color: u32,
}

#[derive(Clone, Debug)]
pub enum Zone {
    /// The same wall-clock time wherever the phone is.
    Floating,
    Named(TimeZone, String),
}

pub struct Event {
    pub uid: String,
    pub calendar: usize,
    pub file: PathBuf,
    pub title: String,
    pub place: String,
    /// As it stands in the file, a link or not.
    pub link: String,
    pub notes: String,
    /// Wall-clock times in `zone`. The end of an all-day event is the day
    /// after its last one.
    pub start: DateTime,
    pub end: DateTime,
    pub all_day: bool,
    pub zone: Zone,
    pub rule: Option<Rule>,
    pub rule_text: String,
    skip: Vec<DateTime>,
    extra: Vec<DateTime>,
    /// The start this one stands in for, when it is one repeat changed alone.
    replaces: Option<DateTime>,
}

/// An event on one of its days, in local time.
#[derive(Clone)]
pub struct Occurrence {
    pub event: Rc<Event>,
    pub start: DateTime,
    pub end: DateTime,
    /// The start in the event's own zone, which names this repeat.
    pub own: DateTime,
}

impl Occurrence {
    pub fn all_day(&self) -> bool {
        self.event.all_day
    }

    pub fn repeats(&self) -> bool {
        self.event.rule.is_some() || self.event.replaces.is_some()
    }

    fn is_first(&self) -> bool {
        self.event.replaces.is_none() && self.own == self.event.start
    }

    /// The first and last day it is shown on.
    pub fn days(&self) -> (i32, i32) {
        let first = day_number(self.start.date());
        let last = (minutes(self.end) - 1).div_euclid(1440) as i32;
        (first, last.max(first))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Repeat {
    Never,
    Every(Freq, i32),
    /// A rule made elsewhere, kept as it is.
    Other(String),
}

impl Repeat {
    fn of(event: &Event) -> Self {
        let Some(rule) = &event.rule else {
            return Repeat::Never;
        };
        if *rule == Rule::every(rule.freq, rule.interval) {
            Repeat::Every(rule.freq, rule.interval)
        } else {
            Repeat::Other(event.rule_text.clone())
        }
    }

    fn text(&self) -> String {
        let (freq, interval) = match self {
            Repeat::Never => return String::new(),
            Repeat::Other(text) => return text.clone(),
            Repeat::Every(freq, interval) => (freq, interval),
        };
        let freq = match freq {
            Freq::Daily => "DAILY",
            Freq::Weekly => "WEEKLY",
            Freq::Monthly => "MONTHLY",
            Freq::Yearly => "YEARLY",
        };
        match interval {
            1 => format!("FREQ={freq}"),
            n => format!("FREQ={freq};INTERVAL={n}"),
        }
    }
}

/// What the editor changes. Times are local; the end of an all-day event is
/// its last day, as people say it.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub title: String,
    pub place: String,
    pub link: String,
    pub calendar: usize,
    pub all_day: bool,
    pub start: DateTime,
    pub end: DateTime,
    pub repeat: Repeat,
}

impl Draft {
    pub fn of(occurrence: &Occurrence) -> Self {
        let event = &occurrence.event;
        let end = match event.all_day {
            true => from_minutes(minutes(occurrence.end) - 1440).max(occurrence.start),
            false => occurrence.end,
        };
        Draft {
            title: event.title.clone(),
            place: event.place.clone(),
            link: event.link.clone(),
            calendar: event.calendar,
            all_day: event.all_day,
            start: occurrence.start,
            end,
            repeat: Repeat::of(event),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Span {
    /// This repeat alone.
    One,
    /// This repeat and all after it.
    Following,
}

type Days = Rc<HashMap<i32, Vec<Occurrence>>>;

pub struct Store {
    root: PathBuf,
    pub calendars: Vec<Calendar>,
    events: Vec<Rc<Event>>,
    zone: TimeZone,
    months: RefCell<HashMap<i32, Days>>,
}

/// `$NOTBORING_CALENDARS`, or where khal and others look too.
pub fn default_root() -> PathBuf {
    if let Some(path) = env::var_os("NOTBORING_CALENDARS") {
        return path.into();
    }
    let data = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let home = || PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/share");
    data.unwrap_or_else(home).join("calendars")
}

/// Marks a calendar whose name was changed.
const NAMED: &str = ".notboring-named";

impl Store {
    /// A new, empty calendar, after all the others.
    pub fn add_calendar(&mut self, name: &str, color: u32) -> io::Result<()> {
        // The letter sorts it behind the numbered ones of the first start.
        let folder = format!("notboring-c{:x}", Timestamp::now().as_microsecond());
        let path = self.root.join(folder);
        fs::create_dir_all(&path)?;
        write_file(&path.join("color"), &format!("#{color:06X}"))?;
        write_file(&path.join("displayname"), name)?;
        self.reload()
    }

    /// Writes down the name calendar `i` has now. Events only know its
    /// place in the list, so none of them has to be read again.
    pub fn keep_name(&self, i: usize) -> io::Result<()> {
        let Calendar { path, name, .. } = &self.calendars[i];
        write_file(&path.join("displayname"), name)?;
        write_file(&path.join(NAMED), "")
    }

    pub fn set_color(&mut self, i: usize, color: u32) -> io::Result<()> {
        let calendar = &mut self.calendars[i];
        calendar.color = color;
        write_file(&calendar.path.join("color"), &format!("#{color:06X}"))
    }

    /// Deletes a calendar with everything in it, for good.
    pub fn remove_calendar(&mut self, i: usize) -> io::Result<()> {
        let path = self.calendars[i].path.clone();
        // Out of sight in one step first: a phone that dies half way
        // through does not leave half a calendar.
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let gone = path.with_file_name(format!(".deleted-{name}"));
        fs::rename(&path, &gone)?;
        self.reload()?;
        fs::remove_dir_all(gone)
    }

    /// Opens the calendars under `root`; an empty folder gets the ones named
    /// in `first`, with their colours.
    pub fn open(root: PathBuf, zone: TimeZone, first: &[(&str, u32)]) -> io::Result<Self> {
        fs::create_dir_all(&root)?;
        let mut store = Store {
            root,
            calendars: vec![],
            events: vec![],
            zone,
            months: Default::default(),
        };
        store.reload()?;
        if store.calendars.is_empty() {
            for (i, (name, color)) in first.iter().enumerate() {
                let path = store.root.join(format!("notboring-{}", i + 1));
                fs::create_dir_all(&path)?;
                write_file(&path.join("displayname"), name)?;
                write_file(&path.join("color"), &format!("#{color:06X}"))?;
            }
            store.reload()?;
        }
        Ok(store)
    }

    /// Reads everything again. A file that cannot be read is left alone.
    pub fn reload(&mut self) -> io::Result<()> {
        self.months.borrow_mut().clear();
        self.calendars.clear();
        self.events.clear();
        let mut folders = vec![];
        find_calendars(&self.root, 2, &mut folders)?;
        folders.sort();
        for path in folders {
            let own = |file: &str| {
                let text = fs::read_to_string(path.join(file)).ok()?;
                Some(text.trim().to_string()).filter(|text| !text.is_empty())
            };
            let folder = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let color = own("color").and_then(|text| {
                u32::from_str_radix(text.trim_start_matches('#').get(..6)?, 16).ok()
            });
            let calendar = self.calendars.len();
            for entry in fs::read_dir(&path)?.flatten() {
                let file = entry.path();
                if file.extension().is_some_and(|e| e == "ics")
                    && let Some(root) = fs::read_to_string(&file).ok().and_then(|t| ical::parse(&t))
                {
                    let events = root.children.iter().filter(|c| c.name == "VEVENT");
                    let events = events.filter_map(|c| read_event(c, calendar, &file));
                    self.events.extend(events.map(Rc::new));
                }
            }
            self.calendars.push(Calendar {
                name: own("displayname").unwrap_or(folder),
                named: path.join(NAMED).exists(),
                color: color.unwrap_or(0x5B6B9E),
                path,
            });
        }
        Ok(())
    }

    fn to_local(&self, at: DateTime, zone: &Zone) -> DateTime {
        match zone {
            Zone::Floating => at,
            Zone::Named(zone, _) => match at.to_zoned_datetime(zone.clone()) {
                Ok(at) => at.with_time_zone(self.zone.clone()).datetime(),
                Err(_) => at,
            },
        }
    }

    /// What is on day `n`: all-day events first, then by their start.
    pub fn day(&self, n: i32) -> Vec<Occurrence> {
        self.month(month_number(from_number(n)))
            .get(&n)
            .cloned()
            .unwrap_or_default()
    }

    /// What is on in month `n`, by day. Worked out once until something changes.
    pub fn month(&self, n: i32) -> Days {
        if let Some(days) = self.months.borrow().get(&n) {
            return days.clone();
        }
        let first = day_number(month_start(n));
        let end = first + month_length(n);
        let mut days: HashMap<i32, Vec<Occurrence>> = HashMap::new();
        for occurrence in self.between(first, end) {
            let (from, to) = occurrence.days();
            for day in from.max(first)..=to.min(end - 1) {
                days.entry(day).or_default().push(occurrence.clone());
            }
        }
        for day in days.values_mut() {
            day.sort_by_key(|o| (!o.all_day(), o.start, minutes(o.start) - minutes(o.end)));
        }
        let days = Rc::new(days);
        self.months.borrow_mut().insert(n, days.clone());
        days
    }

    fn between(&self, first: i32, end: i32) -> Vec<Occurrence> {
        let mut found = vec![];
        for event in &self.events {
            let length = minutes(event.end) - minutes(event.start);
            // A day more on each side for the difference between zones.
            let from = from_number(first - 1 - (length / 1440) as i32 - 1);
            let to = from_number(end + 2);
            let mut starts = match &event.rule {
                Some(rule) => rule.starts(event.start, from, to),
                None => vec![event.start],
            };
            starts.extend(
                event
                    .extra
                    .iter()
                    .filter(|t| t.date() >= from && t.date() < to),
            );
            starts.sort();
            starts.dedup();
            for own in starts.into_iter().filter(|own| !event.skip.contains(own)) {
                let start = self.to_local(own, &event.zone);
                let occurrence = Occurrence {
                    event: event.clone(),
                    start,
                    end: from_minutes(minutes(start) + length),
                    own,
                };
                let (a, b) = occurrence.days();
                if a < end && b >= first {
                    found.push(occurrence);
                }
            }
        }
        // A repeat changed alone takes the place of the one in the series.
        let replaced: Vec<_> = self
            .events
            .iter()
            .filter_map(|e| Some((e.replaces?, e.uid.clone(), e.file.clone())))
            .collect();
        found.retain(|o| {
            o.event.replaces.is_some()
                || !replaced.iter().any(|(at, uid, file)| {
                    *at == o.own && *uid == o.event.uid && *file == o.event.file
                })
        });
        found
    }

    pub fn create(&mut self, draft: &Draft) -> io::Result<()> {
        let mut root = Component::new("VCALENDAR");
        root.set(Prop::new("VERSION", "2.0"));
        root.set(Prop::new("PRODID", "-//Quality//Calendar 0.1//EN"));
        self.add(root, Component::new("VEVENT"), draft)
    }

    /// Writes `event` with what is in `draft` to a file of its own.
    fn add(&mut self, mut root: Component, mut event: Component, draft: &Draft) -> io::Result<()> {
        let now = Timestamp::now();
        let uid = format!(
            "{:x}-{:x}@notboring",
            now.as_nanosecond(),
            std::process::id()
        );
        event.set(Prop::new("UID", &uid));
        self.fill(&mut event, draft);
        root.children.push(event);
        let file = self.calendars[draft.calendar]
            .path
            .join(format!("{uid}.ics"));
        save(&file, &root)?;
        self.reload()
    }

    /// Saves the editor's changes to `occurrence`. `span` says how far they
    /// reach when it repeats.
    pub fn change(&mut self, occurrence: &Occurrence, draft: &Draft, span: Span) -> io::Result<()> {
        if !occurrence.repeats() {
            return self.rewrite(occurrence, draft);
        }
        if span == Span::Following && occurrence.is_first() {
            return self.rewrite(occurrence, draft);
        }
        // The new event begins as a copy, with all that the editor does not
        // show: notes, alarms, what other programs wrote.
        let event = &occurrence.event;
        let mut root = load(&event.file)?;
        let own = root.children.iter().find(|c| {
            let at = c.get("RECURRENCE-ID").and_then(read_time);
            let same = c.name == "VEVENT" && c.text("UID") == event.uid;
            same && at.is_some() == event.replaces.is_some()
                && c.get("DTSTART").and_then(read_time).map(|t| t.0) == Some(event.start)
        });
        let Some(mut copy) = own.cloned() else {
            return Err(io::ErrorKind::NotFound.into());
        };
        root.children.retain(|c| c.name != "VEVENT");
        let was = Draft::of(occurrence);
        let moved = was.start != draft.start || was.repeat != draft.repeat;
        // Days taken out of the series stay out as long as it keeps its days.
        // Days put into it stay with the old one.
        let keep_skips = span == Span::Following && !moved;
        copy.props.retain(|p| match p.name.as_str() {
            "RECURRENCE-ID" | "RDATE" | "SEQUENCE" => false,
            "EXDATE" => keep_skips,
            _ => true,
        });
        let mut draft = draft.clone();
        if span == Span::One {
            draft.repeat = Repeat::Never;
        } else if let Repeat::Other(text) = &draft.repeat
            && let Some(rule) = &occurrence.event.rule
            && let Some(count) = rule.count
        {
            // The series that goes on has only the repeats that were left.
            let left = count
                - rule
                    .count_before(occurrence.event.start, occurrence.own)
                    .min(count);
            let parts = text
                .split(';')
                .map(|part| match part.starts_with("COUNT=") {
                    true => format!("COUNT={left}"),
                    false => part.to_string(),
                });
            draft.repeat = Repeat::Other(parts.collect::<Vec<_>>().join(";"));
        }
        // The new event first: a failure in between leaves one too many, never
        // one too few.
        self.add(root, copy, &draft)?;
        self.remove(occurrence, span)
    }

    fn rewrite(&mut self, occurrence: &Occurrence, draft: &Draft) -> io::Result<()> {
        let event = &occurrence.event;
        let mut root = load(&event.file)?;
        let own = |c: &&mut Component| c.name == "VEVENT" && c.text("UID") == event.uid;
        let Some(component) = root.children.iter_mut().find(own) else {
            return Err(io::ErrorKind::NotFound.into());
        };
        let moved = Draft::of(occurrence).start != draft.start
            || Draft::of(occurrence).repeat != draft.repeat;
        self.fill(component, draft);
        if moved {
            component
                .props
                .retain(|p| p.name != "EXDATE" && p.name != "RDATE");
            root.children
                .retain(|c| c.text("UID") != event.uid || c.get("RECURRENCE-ID").is_none());
        }
        let folder = &self.calendars[draft.calendar].path;
        if draft.calendar == event.calendar {
            save(&event.file, &root)?;
        } else {
            save(
                &folder.join(event.file.file_name().unwrap_or_default()),
                &root,
            )?;
            fs::remove_file(&event.file)?;
        }
        self.reload()
    }

    /// Deletes `occurrence`, and the ones after it when `span` says so.
    pub fn remove(&mut self, occurrence: &Occurrence, span: Span) -> io::Result<()> {
        let event = &occurrence.event;
        let mut root = load(&event.file)?;
        let whole = !occurrence.repeats() || (span == Span::Following && occurrence.is_first());
        if whole {
            root.children
                .retain(|c| c.name != "VEVENT" || c.text("UID") != event.uid);
        } else {
            let id = event.replaces.unwrap_or(occurrence.own);
            root.children.retain(|c| {
                let other = c.name != "VEVENT" || c.text("UID") != event.uid;
                let at = c.get("RECURRENCE-ID").and_then(read_time);
                other || at.is_none_or(|(at, ..)| at != id && !(span == Span::Following && at > id))
            });
            let series = |c: &&mut Component| c.name == "VEVENT" && c.text("UID") == event.uid;
            if let Some(series) = root.children.iter_mut().find(series) {
                match span {
                    Span::One => {
                        let mut skip = series.get("DTSTART").cloned().unwrap_or(Prop::new("", ""));
                        skip.name = "EXDATE".into();
                        skip.value = like(&skip.value, id);
                        series.props.push(skip);
                    }
                    Span::Following => {
                        let before = from_minutes(minutes(id) - 1);
                        let until = match &event.zone {
                            _ if event.all_day => ical::write_date(before.date()),
                            Zone::Floating => ical::write_time(before),
                            Zone::Named(zone, _) => to_utc(before, zone),
                        };
                        let rule = series
                            .get("RRULE")
                            .map(|p| p.value.clone())
                            .unwrap_or_default();
                        let parts = rule.split(';').filter(|p| {
                            let p = p.to_ascii_uppercase();
                            !p.starts_with("UNTIL=") && !p.starts_with("COUNT=")
                        });
                        let rule = parts.collect::<Vec<_>>().join(";");
                        series.set(Prop::new("RRULE", format!("{rule};UNTIL={until}")));
                    }
                }
                stamp(series);
            }
        }
        if root.children.iter().any(|c| c.name == "VEVENT") {
            save(&event.file, &root)?;
        } else {
            fs::remove_file(&event.file)?;
        }
        self.reload()
    }

    fn fill(&self, event: &mut Component, draft: &Draft) {
        event.set(Prop::new("SUMMARY", ical::escape(&draft.title)));
        event.set(Prop::new("LOCATION", ical::escape(&draft.place)));
        // Left alone unless it changed: it may have parameters.
        if address(event) != draft.link {
            event.set(Prop::new("URL", draft.link.clone()));
        }
        event.set(Prop::new("DURATION", ""));
        event.set(Prop::new("RRULE", draft.repeat.text()));
        let name = self.zone.iana_name().filter(|name| *name != "UTC");
        let time = |prop: &str, at: DateTime| {
            let mut prop = Prop::new(prop, "");
            if draft.all_day {
                prop.params.push(("VALUE".into(), "DATE".into()));
                prop.value = ical::write_date(at.date());
            } else if let (Some(name), true) = (name, draft.repeat != Repeat::Never) {
                // A repeating event has to keep its hour when the clocks change.
                prop.params.push(("TZID".into(), name.into()));
                prop.value = ical::write_time(at);
            } else {
                prop.value = to_utc(at, &self.zone);
            }
            prop
        };
        event.set(time("DTSTART", draft.start));
        let end = match draft.all_day {
            true => from_minutes(minutes(draft.end.max(draft.start)) + 1440),
            false => draft.end.max(draft.start),
        };
        event.set(time("DTEND", end));
        stamp(event);
    }
}

/// Folders that hold events or say they are a calendar, `depth` levels down.
fn find_calendars(folder: &Path, depth: u32, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)?.flatten() {
        let path = entry.path();
        if !path.is_dir() || entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let is_calendar = path.join("displayname").exists()
            || path.join("color").exists()
            || fs::read_dir(&path)?
                .flatten()
                .any(|f| f.path().extension().is_some_and(|e| e == "ics"));
        if is_calendar {
            found.push(path);
        } else if depth > 1 {
            find_calendars(&path, depth - 1, found)?;
        }
    }
    Ok(())
}

fn read_event(event: &Component, calendar: usize, file: &Path) -> Option<Event> {
    if event.text("STATUS").eq_ignore_ascii_case("CANCELLED") {
        return None;
    }
    let (start, all_day, zone) = read_time(event.get("DTSTART")?)?;
    let in_zone = |prop: &Prop| {
        let (at, _, other) = read_time(prop)?;
        Some(match (&zone, &other) {
            (Zone::Named(here, a), Zone::Named(there, b)) if a != b => at
                .to_zoned_datetime(there.clone())
                .ok()?
                .with_time_zone(here.clone())
                .datetime(),
            _ => at,
        })
    };
    let length = || ical::parse_duration(&event.get("DURATION")?.value);
    let end = match (event.get("DTEND").and_then(in_zone), length()) {
        (Some(end), _) => end,
        (None, Some(length)) => from_minutes(minutes(start) + length),
        (None, None) if all_day => from_minutes(minutes(start) + 1440),
        (None, None) => start,
    };
    let rule_text = event
        .get("RRULE")
        .map(|p| p.value.clone())
        .unwrap_or_default();
    let until = |text: &str| {
        let mut prop = event.get("DTSTART")?.clone();
        prop.value = text.into();
        Some(match ical::parse_time(text)? {
            (day, None, _) => day.at(23, 59, 59, 0),
            (_, Some(_), true) => in_zone(&prop)?,
            (_, Some(at), false) => at,
        })
    };
    let many = |name: &str| -> Vec<DateTime> {
        let props = event.props.iter().filter(|p| p.name == name);
        let single = props.flat_map(|p| {
            p.value.split(',').map(|value| Prop {
                value: value.into(),
                ..p.clone()
            })
        });
        single.filter_map(|p| in_zone(&p)).collect()
    };
    Some(Event {
        uid: event.text("UID"),
        calendar,
        file: file.into(),
        title: event.text("SUMMARY"),
        place: event.text("LOCATION"),
        link: address(event),
        notes: event.text("DESCRIPTION"),
        end: end.max(start),
        start,
        all_day,
        rule: Rule::parse(&rule_text, until),
        rule_text,
        skip: many("EXDATE"),
        extra: many("RDATE"),
        replaces: event.get("RECURRENCE-ID").and_then(in_zone),
        zone,
    })
}

/// An address is not escaped the way text is.
fn address(event: &Component) -> String {
    event
        .get("URL")
        .map(|prop| prop.value.trim().to_string())
        .unwrap_or_default()
}

fn read_time(prop: &Prop) -> Option<(DateTime, bool, Zone)> {
    Some(match ical::parse_time(&prop.value)? {
        (day, None, _) => (day.at(0, 0, 0, 0), true, Zone::Floating),
        (_, Some(at), true) => (at, false, Zone::Named(TimeZone::UTC, "UTC".into())),
        (_, Some(at), false) => (at, false, prop.param("TZID").map_or(Zone::Floating, zone)),
    })
}

/// Some programs put their own name before the zone's:
/// `/example.org/Europe/Moscow`.
fn zone(id: &str) -> Zone {
    let mut name = id.trim_matches('/');
    loop {
        if let Ok(zone) = TimeZone::get(name) {
            return Zone::Named(zone, name.into());
        }
        match name.split_once('/') {
            Some((_, rest)) => name = rest,
            None => return Zone::Floating,
        }
    }
}

fn to_utc(at: DateTime, zone: &TimeZone) -> String {
    let utc = |at: ZonedDateTime| at.with_time_zone(TimeZone::UTC).datetime();
    let at = at.to_zoned_datetime(zone.clone()).map(utc).unwrap_or(at);
    ical::write_time(at) + "Z"
}

/// `at` in the form `value` has: a date, a time or a time in UTC.
fn like(value: &str, at: DateTime) -> String {
    match value.trim().len() {
        8 => ical::write_date(at.date()),
        _ if value.trim().ends_with('Z') => ical::write_time(at) + "Z",
        _ => ical::write_time(at),
    }
}

fn stamp(event: &mut Component) {
    let now = to_utc(
        Timestamp::now().to_zoned_datetime(TimeZone::UTC).datetime(),
        &TimeZone::UTC,
    );
    let sequence = event.text("SEQUENCE").parse::<u32>().map_or(0, |n| n + 1);
    event.set(Prop::new("DTSTAMP", now.clone()));
    event.set(Prop::new("LAST-MODIFIED", now));
    event.set(Prop::new("SEQUENCE", sequence.to_string()));
}

fn load(file: &Path) -> io::Result<Component> {
    ical::parse(&fs::read_to_string(file)?).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

fn save(file: &Path, root: &Component) -> io::Result<()> {
    let mut text = String::new();
    root.write(&mut text);
    write_file(file, &text)
}

/// Written beside the file and moved over it, so that a full disk or a dead
/// battery leaves the old one.
fn write_file(file: &Path, text: &str) -> io::Result<()> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let new = file.with_file_name(format!(".{name}.tmp"));
    let mut out = fs::File::create(&new)?;
    io::Write::write_all(&mut out, text.as_bytes())?;
    out.sync_all()?;
    fs::rename(new, file)
}

pub fn now() -> DateTime {
    let now = ZonedDateTime::now().datetime();
    now.date().at(now.hour(), now.minute(), 0, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::{Date, date};
    use std::sync::atomic::{AtomicU32, Ordering};

    fn store(zone: &str) -> Store {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "notboring-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let zone = TimeZone::get(zone).unwrap();
        Store::open(
            env::temp_dir().join(name),
            zone,
            &[("A", 0x112233), ("B", 0x445566)],
        )
        .unwrap()
    }

    impl Drop for Store {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.root).ok();
        }
    }

    fn draft(start: DateTime, repeat: Repeat) -> Draft {
        Draft {
            title: "Стендап; срочно".into(),
            place: "".into(),
            link: "".into(),
            calendar: 0,
            all_day: false,
            start,
            end: from_minutes(minutes(start) + 60),
            repeat,
        }
    }

    fn on(store: &Store, d: Date) -> Vec<(String, DateTime)> {
        store
            .day(day_number(d))
            .iter()
            .map(|o| (o.event.title.clone(), o.start))
            .collect()
    }

    fn put(store: &mut Store, file: &str, body: &str) {
        let text = format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{body}END:VCALENDAR\r\n");
        fs::write(store.calendars[0].path.join(file), text).unwrap();
        store.reload().unwrap();
    }

    #[test]
    fn a_link_is_kept_as_it_was_until_it_changes() {
        let mut s = store("UTC");
        let day = date(2026, 12, 31);
        let line = "URL;VALUE=URI:message:%3Ca\\,b%3E\r\n";
        let event =
            format!("BEGIN:VEVENT\r\nUID:1\r\nDTSTART:20261231T100000Z\r\n{line}END:VEVENT\r\n");
        put(&mut s, "1.ics", &event);
        let text = |s: &Store| fs::read_to_string(s.calendars[0].path.join("1.ics")).unwrap();
        let change = |s: &mut Store, edit: fn(&mut Draft)| {
            let o = s.day(day_number(day)).remove(0);
            let mut draft = Draft::of(&o);
            edit(&mut draft);
            s.change(&o, &draft, Span::One).unwrap();
        };
        change(&mut s, |draft| draft.title = "Other".into());
        assert!(text(&s).contains(line));
        change(&mut s, |draft| {
            draft.link = "https://a.example/?b=1,2;3".into()
        });
        assert!(text(&s).contains("\r\nURL:https://a.example/?b=1,2;3\r\n"));
        assert_eq!(
            s.day(day_number(day))[0].event.link,
            "https://a.example/?b=1,2;3"
        );
        change(&mut s, |draft| draft.link = String::new());
        assert!(!text(&s).contains("URL"));
    }

    #[test]
    fn an_event_is_there_after_a_restart() {
        let mut s = store("Europe/Moscow");
        let start = date(2026, 12, 31).at(23, 30, 0, 0);
        s.create(&draft(start, Repeat::Never)).unwrap();
        assert_eq!(
            on(&s, date(2026, 12, 31)),
            [("Стендап; срочно".to_string(), start)]
        );
        // It runs past midnight, into another month and year.
        assert_eq!(on(&s, date(2027, 1, 1)).len(), 1);
        assert!(on(&s, date(2027, 1, 2)).is_empty());
        assert_eq!(s.calendars[1].name, "B");
        assert_eq!(s.calendars[1].color, 0x445566);
    }

    #[test]
    fn an_all_day_event_ends_on_its_last_day() {
        let mut s = store("America/New_York");
        let mut trip = draft(date(2026, 7, 1).at(0, 0, 0, 0), Repeat::Never);
        (trip.all_day, trip.end) = (true, date(2026, 7, 3).at(0, 0, 0, 0));
        s.create(&trip).unwrap();
        assert!(on(&s, date(2026, 6, 30)).is_empty());
        assert_eq!(on(&s, date(2026, 7, 3)).len(), 1);
        assert!(on(&s, date(2026, 7, 4)).is_empty());
        assert_eq!(Draft::of(&s.day(day_number(date(2026, 7, 2)))[0]), trip);
    }

    #[test]
    fn a_repeat_keeps_its_hour_when_the_clocks_change() {
        let mut s = store("Europe/Berlin");
        s.create(&draft(
            date(2026, 3, 27).at(9, 0, 0, 0),
            Repeat::Every(Freq::Daily, 1),
        ))
        .unwrap();
        for d in [
            date(2026, 3, 28),
            date(2026, 3, 29),
            date(2026, 3, 30),
            date(2026, 11, 2),
        ] {
            assert_eq!(on(&s, d)[0].1, d.at(9, 0, 0, 0));
        }
    }

    #[test]
    fn deleting_one_repeat_and_the_rest() {
        let mut s = store("Europe/Berlin");
        let day = |d| date(2026, 3, d);
        s.create(&draft(
            day(25).at(9, 0, 0, 0),
            Repeat::Every(Freq::Daily, 1),
        ))
        .unwrap();
        let at = |s: &Store, d| s.day(day_number(day(d)))[0].clone();
        let one = at(&s, 27);
        s.remove(&one, Span::One).unwrap();
        assert!(on(&s, day(27)).is_empty());
        assert_eq!(on(&s, day(28)).len(), 1);
        let rest = at(&s, 30);
        s.remove(&rest, Span::Following).unwrap();
        assert_eq!(on(&s, day(29)).len(), 1);
        assert!(on(&s, day(30)).is_empty() && on(&s, day(31)).is_empty());
        let first = at(&s, 25);
        s.remove(&first, Span::Following).unwrap();
        assert!(s.events.is_empty());
        assert_eq!(
            fs::read_dir(&s.calendars[0].path).unwrap().count(),
            2,
            "only name and colour"
        );
    }

    #[test]
    fn changing_one_repeat_and_the_rest() {
        let mut s = store("Europe/Moscow");
        let day = |d| date(2026, 5, d);
        s.create(&draft(day(4).at(9, 0, 0, 0), Repeat::Every(Freq::Daily, 1)))
            .unwrap();
        let one = s.day(day_number(day(6)))[0].clone();
        let mut later = Draft::of(&one);
        (later.start, later.end) = (day(6).at(15, 0, 0, 0), day(6).at(16, 0, 0, 0));
        s.change(&one, &later, Span::One).unwrap();
        assert_eq!(
            on(&s, day(6)),
            [("Стендап; срочно".to_string(), day(6).at(15, 0, 0, 0))]
        );
        assert_eq!(on(&s, day(7))[0].1.hour(), 9);

        let rest = s.day(day_number(day(8)))[0].clone();
        let mut new = Draft::of(&rest);
        new.title = "Новый".into();
        s.change(&rest, &new, Span::Following).unwrap();
        assert_eq!(on(&s, day(7))[0].0, "Стендап; срочно");
        for d in [8, 9, 20] {
            assert_eq!(
                on(&s, day(d)),
                [("Новый".to_string(), day(d).at(9, 0, 0, 0))]
            );
        }
    }

    #[test]
    fn a_repeat_changed_alone_or_with_the_rest_keeps_what_others_wrote() {
        let mut s = store("UTC");
        let day = |d| date(2026, 5, d);
        let event = "BEGIN:VEVENT\r\nUID:1\r\nSUMMARY:A\r\nDESCRIPTION:Notes\r\n\
             X-OTHER;P=1:kept\r\nDTSTART:20260504T090000Z\r\nDTEND:20260504T100000Z\r\n\
             RRULE:FREQ=DAILY\r\nEXDATE:20260512T090000Z\r\n\
             BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT5M\r\nEND:VALARM\r\nEND:VEVENT\r\n";
        put(&mut s, "1.ics", event);
        let change = |s: &mut Store, d: Date, title: &str, span| {
            let o = s.day(day_number(d)).remove(0);
            let mut draft = Draft::of(&o);
            draft.title = title.into();
            s.change(&o, &draft, span).unwrap();
            let all = s.day(day_number(d));
            assert_eq!(all.len(), 1);
            assert_eq!(all[0].event.title, title);
            assert_ne!(all[0].event.uid, "1");
            let text = fs::read_to_string(&all[0].event.file).unwrap();
            for kept in ["DESCRIPTION:Notes", "X-OTHER;P=1:kept", "TRIGGER:-PT5M"] {
                assert_eq!(text.matches(kept).count(), 1, "{kept} in {text}");
            }
        };
        change(&mut s, day(6), "One", Span::One);
        assert_eq!(on(&s, day(7))[0].0, "A");
        change(&mut s, day(8), "Rest", Span::Following);
        assert_eq!(on(&s, day(7))[0].0, "A");
        assert_eq!(on(&s, day(6))[0].0, "One");
        assert_eq!(on(&s, day(13))[0].0, "Rest");
        // A day that was deleted from the series does not come back.
        assert!(on(&s, day(12)).is_empty());

        // One that another program changed alone has notes of its own.
        let own = "BEGIN:VEVENT\r\nUID:2\r\nDESCRIPTION:Series\r\n\
             DTSTART:20260601T090000Z\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:2\r\nRECURRENCE-ID:20260602T090000Z\r\n\
             DESCRIPTION:Own\r\nDTSTART:20260602T110000Z\r\nEND:VEVENT\r\n";
        fs::remove_file(s.calendars[0].path.join("1.ics")).unwrap();
        for o in [6, 8].map(|d| s.day(day_number(day(d))).remove(0)) {
            fs::remove_file(&o.event.file).unwrap();
        }
        put(&mut s, "2.ics", own);
        let second = day_number(date(2026, 6, 2));
        let o = s.day(second).remove(0);
        let mut draft = Draft::of(&o);
        draft.title = "Changed".into();
        s.change(&o, &draft, Span::One).unwrap();
        let all = s.day(second);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].event.notes, "Own");
        assert!(!all[0].repeats(), "it stands by itself now");
    }

    #[test]
    fn a_counted_series_keeps_its_count_when_split() {
        let mut s = store("Europe/Moscow");
        let day = |d| date(2026, 5, d);
        s.create(&draft(
            day(1).at(9, 0, 0, 0),
            Repeat::Other("FREQ=DAILY;COUNT=10".into()),
        ))
        .unwrap();
        let rest = s.day(day_number(day(4)))[0].clone();
        s.change(&rest, &Draft::of(&rest), Span::Following).unwrap();
        for d in 1..=10 {
            assert_eq!(on(&s, day(d)).len(), 1, "day {d}");
        }
        assert!(on(&s, day(11)).is_empty());
    }

    #[test]
    fn moving_to_another_calendar_moves_the_file() {
        let mut s = store("Europe/Moscow");
        s.create(&draft(date(2026, 5, 1).at(9, 0, 0, 0), Repeat::Never))
            .unwrap();
        let event = s.day(day_number(date(2026, 5, 1)))[0].clone();
        let mut moved = Draft::of(&event);
        moved.calendar = 1;
        s.change(&event, &moved, Span::One).unwrap();
        assert!(!event.event.file.exists());
        assert_eq!(s.day(day_number(date(2026, 5, 1)))[0].event.calendar, 1);
    }

    #[test]
    fn calendars_come_and_go() {
        let mut s = store("Europe/Moscow");
        let day = date(2026, 12, 31);
        let mut in_b = draft(day.at(9, 0, 0, 0), Repeat::Never);
        s.create(&in_b).unwrap();
        in_b.calendar = 1;
        s.create(&in_b).unwrap();
        s.add_calendar("Спорт", 0xABCDEF).unwrap();
        let names = |s: &Store| {
            s.calendars
                .iter()
                .map(|c| c.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&s), ["A", "B", "Спорт"]);
        assert_eq!(
            (s.calendars[2].color, s.calendars[2].named),
            (0xABCDEF, false)
        );

        s.calendars[1].name = "Дом".into();
        s.keep_name(1).unwrap();
        s.set_color(1, 0x010203).unwrap();
        s.reload().unwrap();
        assert_eq!(names(&s), ["A", "Дом", "Спорт"]);
        assert_eq!(
            (s.calendars[1].color, s.calendars[1].named),
            (0x010203, true)
        );

        // Its events go with it, and those of the others stay theirs.
        let path = s.calendars[0].path.clone();
        s.remove_calendar(0).unwrap();
        assert!(!path.exists());
        assert_eq!(names(&s), ["Дом", "Спорт"]);
        let left = s.day(day_number(day));
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].event.calendar, 0);
        let hidden = fs::read_dir(&s.root).unwrap().flatten();
        assert_eq!(hidden.count(), 2, "nothing is left behind");
    }

    #[test]
    fn events_from_elsewhere() {
        let mut s = store("Europe/Moscow");
        put(
            &mut s,
            "a.ics",
            "BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Call\r\nX-KEEP:yes\r\n\
            DTSTART;TZID=/example.org/America/New_York:20260105T100000\r\nDURATION:PT30M\r\n\
            RRULE:FREQ=WEEKLY;UNTIL=20260119T150000Z\r\nEXDATE;TZID=America/New_York:20260112T100000\r\nEND:VEVENT\r\n",
        );
        assert_eq!(
            on(&s, date(2026, 1, 5))[0].1,
            date(2026, 1, 5).at(18, 0, 0, 0)
        );
        assert!(on(&s, date(2026, 1, 12)).is_empty());
        assert_eq!(on(&s, date(2026, 1, 19)).len(), 1);
        assert!(on(&s, date(2026, 1, 26)).is_empty());

        put(
            &mut s,
            "b.ics",
            "BEGIN:VEVENT\r\nUID:b\r\nSUMMARY:S\r\nDTSTART:20260201T060000Z\r\n\
            DTEND:20260201T070000Z\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:b\r\n\
            RECURRENCE-ID:20260202T060000Z\r\nSUMMARY:Moved\r\nDTSTART:20260202T100000Z\r\n\
            DTEND:20260202T110000Z\r\nEND:VEVENT\r\n",
        );
        assert_eq!(
            on(&s, date(2026, 2, 2)),
            [("Moved".to_string(), date(2026, 2, 2).at(13, 0, 0, 0))]
        );
        assert_eq!(on(&s, date(2026, 2, 3))[0].0, "S");
        // Deleting the changed one does not bring the old one back.
        let moved = s.day(day_number(date(2026, 2, 2)))[0].clone();
        s.remove(&moved, Span::One).unwrap();
        assert!(on(&s, date(2026, 2, 2)).is_empty());
        assert_eq!(on(&s, date(2026, 2, 3)).len(), 1);
    }

    #[test]
    fn saving_keeps_what_others_wrote_and_skips_broken_files() {
        let mut s = store("Europe/Moscow");
        put(
            &mut s,
            "a.ics",
            "BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Old\r\nX-KEEP:yes\r\nDTSTART:20260105T100000Z\r\n\
            BEGIN:VALARM\r\nTRIGGER:-PT5M\r\nEND:VALARM\r\nEND:VEVENT\r\n",
        );
        let broken = s.calendars[0].path.join("broken.ics");
        fs::write(&broken, "BEGIN:VCALENDAR\r\nBEGIN:VEV").unwrap();
        s.reload().unwrap();
        let event = s.day(day_number(date(2026, 1, 5)))[0].clone();
        let mut new = Draft::of(&event);
        new.title = "New".into();
        s.change(&event, &new, Span::One).unwrap();
        let text = fs::read_to_string(s.calendars[0].path.join("a.ics")).unwrap();
        assert!(
            text.contains("X-KEEP:yes")
                && text.contains("TRIGGER:-PT5M")
                && text.contains("SUMMARY:New")
        );
        assert!(broken.exists());
    }
}
