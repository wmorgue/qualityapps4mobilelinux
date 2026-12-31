//! Days as plain numbers. The views and the recurrence rules count days and
//! months, so both get a number: days since 1970 and months since year 0.

use jiff::civil::{Date, DateTime, date};

pub fn day_number(d: Date) -> i32 {
    // Howard Hinnant's days_from_civil.
    let (y, m, day) = (d.year() as i32, d.month() as i32, d.day() as i32);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

pub fn from_number(n: i32) -> Date {
    let z = n + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i32::from(month <= 2);
    date(year as i16, month as i8, day as i8)
}

/// 0 is Monday.
pub fn weekday(d: Date) -> i32 {
    (day_number(d) + 3).rem_euclid(7)
}

pub fn month_number(d: Date) -> i32 {
    d.year() as i32 * 12 + d.month() as i32 - 1
}

/// The first day of month `n`.
pub fn month_start(n: i32) -> Date {
    date(n.div_euclid(12) as i16, n.rem_euclid(12) as i8 + 1, 1)
}

pub fn month_length(n: i32) -> i32 {
    day_number(month_start(n + 1)) - day_number(month_start(n))
}

pub fn add_days(d: Date, n: i32) -> Date {
    from_number(day_number(d) + n)
}

/// Minutes since 1970, for differences between two wall-clock times.
pub fn minutes(t: DateTime) -> i64 {
    day_number(t.date()) as i64 * 1440 + t.hour() as i64 * 60 + t.minute() as i64
}

pub fn from_minutes(n: i64) -> DateTime {
    let day = from_number(n.div_euclid(1440) as i32);
    let rest = n.rem_euclid(1440);
    day.at((rest / 60) as i8, (rest % 60) as i8, 0, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_numbers_go_there_and_back() {
        assert_eq!(day_number(date(1970, 1, 1)), 0);
        assert_eq!(day_number(date(2000, 3, 1)), 11_017);
        let mut last = date(1899, 12, 31);
        for n in day_number(date(1900, 1, 1))..day_number(date(2101, 1, 1)) {
            let d = from_number(n);
            assert_eq!(day_number(d), n);
            assert_eq!(last.tomorrow().unwrap(), d);
            assert_eq!(weekday(d), d.weekday().to_monday_zero_offset() as i32);
            last = d;
        }
    }

    #[test]
    fn months_have_their_lengths() {
        assert_eq!(month_length(month_number(date(2028, 2, 1))), 29);
        assert_eq!(month_length(month_number(date(2100, 2, 1))), 28);
        assert_eq!(month_length(month_number(date(2026, 12, 9))), 31);
    }

    #[test]
    fn minutes_cross_midnight() {
        let late = date(2026, 12, 31).at(23, 45, 0, 0);
        assert_eq!(
            from_minutes(minutes(late) + 30),
            date(2027, 1, 1).at(0, 15, 0, 0)
        );
    }
}
