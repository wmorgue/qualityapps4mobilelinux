//! iCalendar text: reading it into components and writing them back with
//! everything this app does not know about kept as it was.

use jiff::civil::{Date, DateTime};

#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub value: String,
}

impl Prop {
    pub fn new(name: &str, value: impl Into<String>) -> Self {
        Prop {
            name: name.into(),
            params: vec![],
            value: value.into(),
        }
    }

    pub fn param(&self, name: &str) -> Option<&str> {
        let mut params = self.params.iter();
        params
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn parse(line: &str) -> Option<Self> {
        // Quoted parameter values may hold ':' and ';'.
        let (mut quoted, mut cuts, mut colon) = (false, vec![], None);
        for (i, c) in line.char_indices() {
            match c {
                '"' => quoted = !quoted,
                ';' if !quoted => cuts.push(i),
                ':' if !quoted => {
                    colon = Some(i);
                    break;
                }
                _ => {}
            }
        }
        let colon = colon?;
        cuts.push(colon);
        let name = line[..cuts[0]].to_ascii_uppercase();
        let params = cuts.windows(2).filter_map(|cut| {
            let (name, value) = line[cut[0] + 1..cut[1]].split_once('=')?;
            Some((
                name.to_ascii_uppercase(),
                value.trim_matches('"').to_string(),
            ))
        });
        Some(Prop {
            params: params.collect(),
            value: line[colon + 1..].to_string(),
            name,
        })
    }

    fn write(&self, out: &mut String) {
        let mut line = self.name.clone();
        for (name, value) in &self.params {
            let quote = if value.contains([':', ';', ',']) {
                "\""
            } else {
                ""
            };
            line += &format!(";{name}={quote}{value}{quote}");
        }
        line.push(':');
        line += &self.value;
        // Lines are folded after 75 bytes, never inside a character.
        let mut room = 75;
        for c in line.chars() {
            if c.len_utf8() > room {
                *out += "\r\n ";
                room = 74;
            }
            room -= c.len_utf8();
            out.push(c);
        }
        *out += "\r\n";
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Component {
    pub name: String,
    pub props: Vec<Prop>,
    pub children: Vec<Component>,
}

impl Component {
    pub fn new(name: &str) -> Self {
        Component {
            name: name.into(),
            ..Default::default()
        }
    }

    pub fn get(&self, name: &str) -> Option<&Prop> {
        self.props.iter().find(|p| p.name == name)
    }

    /// The value of a text property, unescaped.
    pub fn text(&self, name: &str) -> String {
        self.get(name)
            .map(|p| unescape(&p.value))
            .unwrap_or_default()
    }

    /// Puts `prop` where the old one was; an empty value removes it.
    pub fn set(&mut self, prop: Prop) {
        let at = self.props.iter().position(|p| p.name == prop.name);
        self.props.retain(|p| p.name != prop.name);
        if !prop.value.is_empty() {
            let at = at.unwrap_or(self.props.len()).min(self.props.len());
            self.props.insert(at, prop);
        }
    }

    pub fn write(&self, out: &mut String) {
        *out += &format!("BEGIN:{}\r\n", self.name);
        self.props.iter().for_each(|p| p.write(out));
        self.children.iter().for_each(|c| c.write(out));
        *out += &format!("END:{}\r\n", self.name);
    }
}

/// The first VCALENDAR in `text`.
pub fn parse(text: &str) -> Option<Component> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let text = text.replace("\n ", "").replace("\n\t", "");
    let mut open: Vec<Component> = vec![];
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let Some(prop) = Prop::parse(line) else {
            continue;
        };
        match prop.name.as_str() {
            "BEGIN" => open.push(Component::new(&prop.value.trim().to_ascii_uppercase())),
            "END" => {
                let done = open.pop()?;
                match open.last_mut() {
                    Some(parent) => parent.children.push(done),
                    None => return (done.name == "VCALENDAR").then_some(done),
                }
            }
            _ => open.last_mut()?.props.push(prop),
        }
    }
    None
}

pub fn escape(text: &str) -> String {
    let text = text
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,");
    text.replace("\r\n", "\n").replace('\n', "\\n")
}

pub fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out
}

/// `20261231` or `20261231T140000`, and whether it ended in `Z`.
pub fn parse_time(text: &str) -> Option<(Date, Option<DateTime>, bool)> {
    let text = text.trim();
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i16>().ok();
    let day = Date::new(number(0..4)?, number(4..6)? as i8, number(6..8)? as i8).ok()?;
    if text.len() == 8 {
        return Some((day, None, false));
    }
    let (hour, minute, second) = (number(9..11)?, number(11..13)?, number(13..15)?);
    let time = jiff::civil::Time::new(hour as i8, minute as i8, second.min(59) as i8, 0).ok()?;
    Some((day, Some(day.to_datetime(time)), text.ends_with('Z')))
}

pub fn write_date(d: Date) -> String {
    format!("{:04}{:02}{:02}", d.year(), d.month(), d.day())
}

pub fn write_time(t: DateTime) -> String {
    format!(
        "{}T{:02}{:02}{:02}",
        write_date(t.date()),
        t.hour(),
        t.minute(),
        t.second()
    )
}

/// `P1D`, `PT1H30M`, `P2W`, in minutes.
pub fn parse_duration(text: &str) -> Option<i64> {
    let (sign, text) = match text.trim().strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.trim().trim_start_matches('+')),
    };
    let (mut total, mut number) = (0, String::new());
    for c in text.strip_prefix('P')?.chars() {
        let unit = match c {
            '0'..='9' => {
                number.push(c);
                continue;
            }
            'T' => continue,
            'W' => 7 * 1440 * 60,
            'D' => 1440 * 60,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        total += number.parse::<i64>().ok()? * unit;
        number.clear();
    }
    Some(sign * total / 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FROM_ICLOUD: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:a-1\r\n\
        DTSTART;TZID=Europe/Moscow:20261231T140000\r\nSUMMARY:Обед\\, потом кофе\r\n\
        X-APPLE-STRUCTURED-LOCATION;VALUE=URI;X-TITLE=\"Кафе: у моря; терраса\":geo:59.9,\r\n 30.3\r\n\
        BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    #[test]
    fn what_we_do_not_know_survives() {
        let calendar = parse(FROM_ICLOUD).unwrap();
        let event = &calendar.children[0];
        assert_eq!(event.text("SUMMARY"), "Обед, потом кофе");
        let place = event.get("X-APPLE-STRUCTURED-LOCATION").unwrap();
        assert_eq!(place.param("X-TITLE"), Some("Кафе: у моря; терраса"));
        assert_eq!(place.value, "geo:59.9,30.3");
        assert_eq!(event.children[0].name, "VALARM");
        let mut text = String::new();
        calendar.write(&mut text);
        assert!(text.lines().all(|line| line.len() <= 76));
        assert_eq!(parse(&text).unwrap(), calendar);
    }

    #[test]
    fn text_goes_there_and_back() {
        let text = "a; b, c\\d\nдве строки";
        assert_eq!(unescape(&escape(text)), text);
    }

    #[test]
    fn broken_text_is_refused_quietly() {
        assert!(parse("").is_none());
        assert!(parse("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n").is_none());
        assert!(parse("END:VEVENT").is_none());
        assert!(parse_time("2026").is_none());
        assert!(parse_time("20261345").is_none());
        assert!(parse_time("дата").is_none());
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("PT1H30M"), Some(90));
        assert_eq!(parse_duration("P1D"), Some(1440));
        assert_eq!(parse_duration("-P1W"), Some(-10080));
    }
}
