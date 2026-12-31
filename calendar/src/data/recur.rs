//! Repeating events: RFC 5545 recurrence rules, on wall-clock time.
//!
//! An event at 9:00 stays at 9:00 when the clocks change, so rules are worked
//! out on plain dates in the event's own time zone.

use jiff::civil::{Date, DateTime};

use crate::data::dates::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub freq: Freq,
    pub interval: i32,
    pub count: Option<u32>,
    /// The last start allowed, in the event's zone.
    pub until: Option<DateTime>,
    /// Which one in the period (0 for all of them) and the weekday, 0 Monday.
    pub by_day: Vec<(i32, i32)>,
    pub by_month_day: Vec<i32>,
    pub by_month: Vec<i32>,
    pub by_set_pos: Vec<i32>,
    pub week_start: i32,
}

const DAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
/// How many periods in a row may give no day before a rule is given up:
/// 29 February comes back after 8 years at most.
const EMPTY_PERIODS: u32 = 1500;

impl Rule {
    pub fn every(freq: Freq, interval: i32) -> Self {
        Rule {
            freq,
            interval,
            count: None,
            until: None,
            by_day: vec![],
            by_month_day: vec![],
            by_month: vec![],
            by_set_pos: vec![],
            week_start: 0,
        }
    }

    /// `None` for what this calendar cannot work out, such as hourly rules.
    /// `until` reads the UNTIL value, which may be in UTC.
    pub fn parse(text: &str, until: impl Fn(&str) -> Option<DateTime>) -> Option<Self> {
        let mut freq = None;
        let mut rule = Rule::every(Freq::Daily, 1);
        fn numbers(value: &str) -> Option<Vec<i32>> {
            value.split(',').map(|n| n.trim().parse().ok()).collect()
        }
        for part in text.split(';').filter(|part| !part.is_empty()) {
            let (key, value) = part.split_once('=')?;
            match key.to_ascii_uppercase().as_str() {
                "FREQ" => {
                    freq = Some(match value.to_ascii_uppercase().as_str() {
                        "DAILY" => Freq::Daily,
                        "WEEKLY" => Freq::Weekly,
                        "MONTHLY" => Freq::Monthly,
                        "YEARLY" => Freq::Yearly,
                        _ => return None,
                    })
                }
                "INTERVAL" => rule.interval = value.parse().ok().filter(|n| *n > 0)?,
                "COUNT" => rule.count = Some(value.parse().ok()?),
                "UNTIL" => rule.until = Some(until(value)?),
                "BYDAY" => {
                    for day in value.split(',') {
                        let day = day.trim().to_ascii_uppercase();
                        let name = day.get(day.len().checked_sub(2)?..)?;
                        let which = &day[..day.len() - 2];
                        let weekday = DAYS.iter().position(|d| *d == name)? as i32;
                        let which = if which.is_empty() {
                            0
                        } else {
                            which.parse().ok()?
                        };
                        rule.by_day.push((which, weekday));
                    }
                }
                "BYMONTHDAY" => rule.by_month_day = numbers(value)?,
                "BYMONTH" => rule.by_month = numbers(value)?,
                "BYSETPOS" => rule.by_set_pos = numbers(value)?,
                "WKST" => {
                    let value = value.to_ascii_uppercase();
                    rule.week_start = DAYS.iter().position(|d| *d == value)? as i32
                }
                _ => return None,
            }
        }
        rule.freq = freq?;
        Some(rule)
    }

    fn day_fits(&self, d: Date) -> bool {
        (self.by_month.is_empty() || self.by_month.contains(&(d.month() as i32)))
            && (self.by_month_day.is_empty()
                || self
                    .by_month_day
                    .iter()
                    .any(|n| month_day(month_number(d), *n) == Some(d)))
            && (self.by_day.is_empty() || self.by_day.iter().any(|(_, w)| *w == weekday(d)))
    }

    /// The rule's days in month `n`; `day` is the event's own day of the month.
    fn month(&self, n: i32, day: i32) -> Vec<Date> {
        if !self.by_month_day.is_empty() {
            let days = self.by_month_day.iter().filter_map(|d| month_day(n, *d));
            days.filter(|d| self.day_fits(*d)).collect()
        } else if !self.by_day.is_empty() {
            let first = day_number(month_start(n));
            weekdays(first, first + month_length(n), &self.by_day)
        } else {
            month_day(n, day).into_iter().collect()
        }
    }

    /// The days of the period `k` steps after the one `start` is in.
    fn period(&self, start: Date, k: i32) -> Vec<Date> {
        let step = k * self.interval;
        let day = start.day() as i32;
        let mut days = match self.freq {
            Freq::Daily => {
                let d = add_days(start, step);
                if self.day_fits(d) { vec![d] } else { vec![] }
            }
            Freq::Weekly => {
                let into = (weekday(start) - self.week_start).rem_euclid(7);
                let first = day_number(start) - into + step * 7;
                (first..first + 7)
                    .map(from_number)
                    .filter(|d| {
                        let own = self.by_day.is_empty() && weekday(*d) == weekday(start);
                        (own || !self.by_day.is_empty()) && self.day_fits(*d)
                    })
                    .collect()
            }
            Freq::Monthly => {
                let n = month_number(start) + step;
                if self.by_month.is_empty() || self.by_month.contains(&(n.rem_euclid(12) + 1)) {
                    self.month(n, day)
                } else {
                    vec![]
                }
            }
            Freq::Yearly => {
                let year = (start.year() as i32 + step) * 12;
                if !self.by_month.is_empty() {
                    let months = self.by_month.iter().filter(|m| (1..=12).contains(*m));
                    months.flat_map(|m| self.month(year + m - 1, day)).collect()
                } else if !self.by_month_day.is_empty() {
                    (0..12).flat_map(|m| self.month(year + m, day)).collect()
                } else if !self.by_day.is_empty() {
                    let first = day_number(month_start(year));
                    weekdays(first, day_number(month_start(year + 12)), &self.by_day)
                } else {
                    let month = year + start.month() as i32 - 1;
                    month_day(month, day).into_iter().collect()
                }
            }
        };
        days.sort();
        days.dedup();
        if self.by_set_pos.is_empty() {
            return days;
        }
        let len = days.len() as i32;
        let mut chosen: Vec<_> = self
            .by_set_pos
            .iter()
            .map(|n| if *n > 0 { n - 1 } else { len + n })
            .filter(|n| (0..len).contains(n))
            .map(|n| days[n as usize])
            .collect();
        chosen.sort();
        chosen.dedup();
        chosen
    }

    /// The first period that can hold a day at or after `from`.
    fn skip_to(&self, start: Date, from: Date) -> i32 {
        let apart = match self.freq {
            Freq::Daily => day_number(from) - day_number(start),
            Freq::Weekly => (day_number(from) - day_number(start)) / 7 - 1,
            Freq::Monthly => month_number(from) - month_number(start),
            Freq::Yearly => (from.year() - start.year()) as i32,
        };
        (apart / self.interval - 1).max(0)
    }

    /// The starts on the days `from..to`. An event that began earlier and is
    /// still going on is the caller's to ask for, with an earlier `from`.
    pub fn starts(&self, start: DateTime, from: Date, to: Date) -> Vec<DateTime> {
        let mut found = vec![];
        self.walk(start, from, |at, _| {
            if at.date() >= to {
                return false;
            }
            if at.date() >= from {
                found.push(at);
            }
            true
        });
        found
    }

    /// How many starts come before `at`.
    pub fn count_before(&self, start: DateTime, at: DateTime) -> u32 {
        let mut before = 0;
        self.walk(start, start.date(), |t, n| {
            before = n;
            let earlier = t < at;
            if earlier {
                before = n + 1;
            }
            earlier
        });
        before
    }

    /// Calls `each` with every start and its number until it says stop. Without
    /// COUNT the walk begins near `from`, and the numbers mean nothing.
    fn walk(&self, start: DateTime, from: Date, mut each: impl FnMut(DateTime, u32) -> bool) {
        let first = match self.count {
            Some(_) => 0,
            None => self.skip_to(start.date(), from),
        };
        let (mut number, mut empty) = (0, 0);
        for k in first.. {
            let days = self.period(start.date(), k);
            empty = if days.is_empty() { empty + 1 } else { 0 };
            if empty > EMPTY_PERIODS {
                return;
            }
            for day in days {
                let at = day.to_datetime(start.time());
                if at < start {
                    continue;
                }
                let over = self.count.is_some_and(|count| number >= count)
                    || self.until.is_some_and(|until| at > until);
                if over || day.year() > 2200 || !each(at, number) {
                    return;
                }
                number += 1;
            }
        }
    }
}

/// Day `day` of month `n`, counted from its end when negative.
fn month_day(n: i32, day: i32) -> Option<Date> {
    let length = month_length(n);
    let day = if day < 0 { length + day + 1 } else { day };
    (1..=length)
        .contains(&day)
        .then(|| add_days(month_start(n), day - 1))
}

/// The weekdays `by_day` picks out of the days `first..end`.
fn weekdays(first: i32, end: i32, by_day: &[(i32, i32)]) -> Vec<Date> {
    let mut days = vec![];
    for (which, day) in by_day {
        let from = first + (day - weekday(from_number(first))).rem_euclid(7);
        let all: Vec<i32> = (from..end).step_by(7).collect();
        let len = all.len() as i32;
        match *which {
            0 => days.extend(all),
            n if n > 0 && n <= len => days.push(all[n as usize - 1]),
            n if n < 0 && -n <= len => days.push(all[(len + n) as usize]),
            _ => {}
        }
    }
    days.into_iter().map(from_number).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn rule(text: &str) -> Rule {
        Rule::parse(text, |t| {
            t.get(..8)?.parse::<Date>().ok().map(|d| d.at(23, 59, 0, 0))
        })
        .unwrap()
    }

    fn days(text: &str, start: Date, from: Date, to: Date) -> Vec<String> {
        let starts = rule(text).starts(start.at(9, 0, 0, 0), from, to);
        starts.iter().map(|t| t.date().to_string()).collect()
    }

    #[test]
    fn the_31st_skips_short_months() {
        let got = days(
            "FREQ=MONTHLY",
            date(2026, 1, 31),
            date(2026, 1, 1),
            date(2026, 8, 1),
        );
        assert_eq!(
            got,
            ["2026-01-31", "2026-03-31", "2026-05-31", "2026-07-31"]
        );
    }

    #[test]
    fn leap_day_birthdays_wait_for_leap_years() {
        let got = days(
            "FREQ=YEARLY",
            date(2024, 2, 29),
            date(2025, 1, 1),
            date(2033, 1, 1),
        );
        assert_eq!(got, ["2028-02-29", "2032-02-29"]);
        let got = days(
            "FREQ=YEARLY",
            date(2096, 2, 29),
            date(2097, 1, 1),
            date(2105, 1, 1),
        );
        assert_eq!(got, ["2104-02-29"]);
    }

    #[test]
    fn count_is_kept_far_from_the_start() {
        let got = days(
            "FREQ=DAILY;COUNT=40",
            date(2026, 1, 1),
            date(2026, 2, 8),
            date(2027, 1, 1),
        );
        assert_eq!(got, ["2026-02-08", "2026-02-09"]);
    }

    #[test]
    fn every_other_week_on_two_days() {
        let text = "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU;WKST=MO";
        let got = days(text, date(1997, 8, 5), date(1997, 8, 1), date(1997, 9, 1));
        assert_eq!(
            got,
            ["1997-08-05", "1997-08-10", "1997-08-19", "1997-08-24"]
        );
        // The RFC's own example of what WKST changes.
        let got = days(
            &text.replace("WKST=MO", "WKST=SU"),
            date(1997, 8, 5),
            date(1997, 8, 1),
            date(1997, 9, 1),
        );
        assert_eq!(
            got,
            ["1997-08-05", "1997-08-17", "1997-08-19", "1997-08-31"]
        );
    }

    #[test]
    fn last_friday_and_last_workday() {
        let got = days(
            "FREQ=MONTHLY;BYDAY=-1FR",
            date(2026, 1, 1),
            date(2026, 1, 1),
            date(2026, 4, 1),
        );
        assert_eq!(got, ["2026-01-30", "2026-02-27", "2026-03-27"]);
        let text = "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1";
        let got = days(text, date(2026, 1, 1), date(2026, 1, 1), date(2026, 6, 1));
        assert_eq!(
            got,
            [
                "2026-01-30",
                "2026-02-27",
                "2026-03-31",
                "2026-04-30",
                "2026-05-29"
            ]
        );
    }

    #[test]
    fn until_is_included_and_counting_works() {
        let got = days(
            "FREQ=WEEKLY;UNTIL=20260115",
            date(2026, 1, 1),
            date(2026, 1, 1),
            date(2027, 1, 1),
        );
        assert_eq!(got, ["2026-01-01", "2026-01-08", "2026-01-15"]);
        let weekly = rule("FREQ=WEEKLY;COUNT=10");
        let start = date(2026, 1, 1).at(9, 0, 0, 0);
        assert_eq!(weekly.count_before(start, start), 0);
        assert_eq!(
            weekly.count_before(start, date(2026, 1, 22).at(9, 0, 0, 0)),
            3
        );
    }

    #[test]
    fn a_rule_without_days_ends() {
        assert!(
            days(
                "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30",
                date(2026, 1, 1),
                date(2026, 1, 1),
                date(2199, 1, 1)
            )
            .is_empty()
        );
        assert!(Rule::parse("FREQ=HOURLY", |_| None).is_none());
    }

    #[test]
    fn jumping_ahead_gives_the_same_days_as_walking() {
        for text in [
            "FREQ=DAILY;INTERVAL=3",
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE,SU",
            "FREQ=WEEKLY;WKST=SU;INTERVAL=3;BYDAY=SU,SA",
            "FREQ=MONTHLY;INTERVAL=5;BYMONTHDAY=-1,15",
            "FREQ=YEARLY;INTERVAL=2;BYMONTH=3,11;BYDAY=2TU",
            "FREQ=YEARLY;BYDAY=-1SU",
        ] {
            let start = date(2020, 2, 12);
            let all = days(text, start, start, date(2031, 1, 1));
            for from in (0..3900).step_by(37).map(|n| add_days(start, n)) {
                let tail: Vec<_> = all
                    .iter()
                    .filter(|d| **d >= from.to_string())
                    .cloned()
                    .collect();
                assert_eq!(
                    days(text, start, from, date(2031, 1, 1)),
                    tail,
                    "{text} from {from}"
                );
            }
        }
    }
}
