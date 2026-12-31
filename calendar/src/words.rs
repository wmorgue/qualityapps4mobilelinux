//! What the app says, in Russian and English.

use std::env;

use jiff::civil::{Date, DateTime};

use crate::data::dates::{from_number, weekday};
use crate::data::recur::{Freq, Rule};
use crate::device::denial::Denial;
use crate::device::prefs::{Language, Prefs};

#[derive(Clone, Copy, PartialEq)]
pub struct Words {
    pub russian: bool,
    /// 0 is Monday.
    pub week_start: i32,
    /// Hours go to 12 twice a day.
    pub twelve: bool,
}

const MONTHS: [[&str; 12]; 3] = [
    [
        "Январь",
        "Февраль",
        "Март",
        "Апрель",
        "Май",
        "Июнь",
        "Июль",
        "Август",
        "Сентябрь",
        "Октябрь",
        "Ноябрь",
        "Декабрь",
    ],
    [
        "января",
        "февраля",
        "марта",
        "апреля",
        "мая",
        "июня",
        "июля",
        "августа",
        "сентября",
        "октября",
        "ноября",
        "декабря",
    ],
    [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
];
const DAYS: [[&str; 7]; 4] = [
    [
        "Понедельник",
        "Вторник",
        "Среда",
        "Четверг",
        "Пятница",
        "Суббота",
        "Воскресенье",
    ],
    ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"],
    [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ],
    ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
];

impl Words {
    /// What is set in the app goes first, then `NOTBORING_LANG`, Denial's
    /// settings and the locale. English where none of them says.
    pub fn new(prefs: &Prefs, denial: &Denial) -> Self {
        let names = ["LC_ALL", "LC_MESSAGES", "LANG"];
        let set = |name: &str| env::var(name).ok().filter(|value| !value.is_empty());
        let system = names.into_iter().find_map(set).unwrap_or_default();
        let locale = match set("NOTBORING_LANG") {
            Some(own) => own,
            None if denial.english && system.starts_with("ru") => String::new(),
            None => system,
        };
        Self::choose(prefs, denial, &locale)
    }

    fn choose(prefs: &Prefs, denial: &Denial, locale: &str) -> Self {
        let american = locale == "en" || locale.starts_with("en_US");
        Words {
            russian: match prefs.language {
                Some(language) => language == Language::Russian,
                None => locale.starts_with("ru"),
            },
            week_start: prefs.week_start.unwrap_or(if american { 6 } else { 0 }),
            twelve: prefs.twelve.or(denial.twelve).unwrap_or(american),
        }
    }

    pub fn pick(&self, russian: &'static str, english: &'static str) -> &'static str {
        if self.russian { russian } else { english }
    }

    /// `month` counts from 0.
    pub fn month(&self, month: i32) -> &'static str {
        MONTHS[if self.russian { 0 } else { 2 }][month as usize]
    }

    pub fn day_name(&self, weekday: i32) -> &'static str {
        DAYS[if self.russian { 0 } else { 2 }][weekday as usize]
    }

    pub fn day_short(&self, weekday: i32) -> &'static str {
        DAYS[if self.russian { 1 } else { 3 }][weekday as usize]
    }

    /// `31 декабря`
    pub fn date(&self, d: Date) -> String {
        let month = d.month() as usize - 1;
        match self.russian {
            true => format!("{} {}", d.day(), MONTHS[1][month]),
            false => format!("{} {}", d.day(), MONTHS[2][month]),
        }
    }

    /// `чт, 31 дек`
    pub fn short_date(&self, d: Date) -> String {
        let month: String = match self.russian {
            true => MONTHS[1][d.month() as usize - 1].chars().take(3).collect(),
            false => MONTHS[2][d.month() as usize - 1].chars().take(3).collect(),
        };
        format!("{}, {} {}", self.day_short(weekday(d)), d.day(), month)
    }

    pub fn long_date(&self, d: Date) -> String {
        format!("{}, {}", self.day_name(weekday(d)), self.date(d))
    }

    pub fn every(&self, freq: Freq, interval: i32) -> String {
        let text = match (freq, interval) {
            (Freq::Daily, 1) => self.pick("Каждый день", "Every day"),
            (Freq::Weekly, 1) => self.pick("Каждую неделю", "Every week"),
            (Freq::Monthly, 1) => self.pick("Каждый месяц", "Every month"),
            (Freq::Yearly, 1) => self.pick("Каждый год", "Every year"),
            (Freq::Weekly, 2) => self.pick("Раз в 2 недели", "Every 2 weeks"),
            (freq, n) => {
                let unit = match freq {
                    Freq::Daily => self.pick("дн.", "days"),
                    Freq::Weekly => self.pick("нед.", "weeks"),
                    Freq::Monthly => self.pick("мес.", "months"),
                    Freq::Yearly => self.pick("г.", "years"),
                };
                return format!("{} {n} {unit}", self.pick("Раз в", "Every"));
            }
        };
        text.into()
    }

    pub fn rule(&self, rule: &Rule) -> String {
        let mut text = self.every(rule.freq, rule.interval);
        if !rule.by_day.is_empty() && rule.freq == Freq::Weekly {
            let mut days: Vec<_> = rule.by_day.iter().map(|(_, d)| *d).collect();
            days.sort();
            let days: Vec<_> = days.into_iter().map(|d| self.day_short(d)).collect();
            text += &format!(": {}", days.join(", "));
        }
        if let Some(until) = rule.until {
            text += &format!(" {} {}", self.pick("до", "until"), self.date(until.date()));
            text += &format!(" {}", until.year());
        }
        text
    }

    /// `дек`, `dec`
    pub fn month_short(&self, d: Date) -> String {
        let name = MONTHS[if self.russian { 1 } else { 2 }][d.month() as usize - 1];
        name.chars().take(3).collect::<String>().to_lowercase()
    }

    /// A day as one speaks of it: today, tomorrow, or the day of the week.
    pub fn near_day(&self, n: i32, today: i32) -> &'static str {
        match n - today {
            -1 => self.pick("Вчера", "Yesterday"),
            0 => self.pick("Сегодня", "Today"),
            1 => self.pick("Завтра", "Tomorrow"),
            _ => self.day_name(weekday(from_number(n))),
        }
    }

    pub fn part(&self, i: usize) -> &'static str {
        match i {
            0 => self.pick("Утро", "Morning"),
            1 => self.pick("День", "Afternoon"),
            _ => self.pick("Вечер", "Night"),
        }
    }

    /// The hours a part of the day takes.
    pub fn hours(&self, from: i64, to: i64) -> String {
        let (from, to) = match self.twelve {
            true => (twelve(from), twelve(to)),
            false => (from.to_string(), to.to_string()),
        };
        match self.russian {
            true => format!("с {from} до {to}"),
            false => format!("{from} to {to}"),
        }
    }

    pub fn time(&self, t: DateTime) -> String {
        if !self.twelve {
            return format!("{:02}:{:02}", t.hour(), t.minute());
        }
        let half = if t.hour() < 12 { "am" } else { "pm" };
        format!("{}:{:02} {half}", (t.hour() + 11) % 12 + 1, t.minute())
    }
}

/// `12am`, `6pm`
fn twelve(hour: i64) -> String {
    let half = if hour % 24 < 12 { "am" } else { "pm" };
    format!("{}{half}", (hour + 11) % 12 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn the_language_is_what_was_set_last() {
        let usual = Denial::parse("");
        let mut prefs = Prefs::default();
        let words = |prefs: &Prefs, locale: &str| Words::choose(prefs, &usual, locale);
        // Phones leave the locale at this.
        assert!(!words(&prefs, "C.UTF-8").russian);
        assert!(words(&prefs, "ru_RU.UTF-8").russian);
        let american = words(&prefs, "en_US.UTF-8");
        assert_eq!((american.week_start, american.twelve), (6, true));
        prefs.language = Some(Language::Russian);
        prefs.twelve = Some(false);
        let set = words(&prefs, "en_US.UTF-8");
        assert_eq!((set.russian, set.week_start, set.twelve), (true, 6, false));
    }

    #[test]
    fn hours_on_both_clocks() {
        let mut words = Words {
            russian: false,
            week_start: 6,
            twelve: true,
        };
        let at = |h, m| date(2026, 2, 7).at(h, m, 0, 0);
        assert_eq!(words.time(at(0, 5)), "12:05 am");
        assert_eq!(words.time(at(12, 30)), "12:30 pm");
        assert_eq!(words.time(at(23, 0)), "11:00 pm");
        assert_eq!(words.hours(0, 12), "12am to 12pm");
        assert_eq!(words.hours(18, 24), "6pm to 12am");
        words.twelve = false;
        assert_eq!(words.time(at(7, 30)), "07:30");
    }
}
