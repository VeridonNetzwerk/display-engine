// SPDX-License-Identifier: GPL-3.0-or-later
//! Time and date according to fixed patterns, with custom month and day names (DE/EN).

use crate::model::ClockFormat;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    /// 0 = Sunday
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

const DAYS_DE: [&str; 7] = [
    "Sonntag",
    "Montag",
    "Dienstag",
    "Mittwoch",
    "Donnerstag",
    "Freitag",
    "Samstag",
];
const DAYS_EN: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTHS_DE: [&str; 12] = [
    "Januar",
    "Februar",
    "März",
    "April",
    "Mai",
    "Juni",
    "Juli",
    "August",
    "September",
    "Oktober",
    "November",
    "Dezember",
];
const MONTHS_EN: [&str; 12] = [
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
];

/// Names and date pattern of a language (from the language files of the interface). Pattern: `{d}`
/// day, `{m}` month (both two digits), `{y}` year, `{day}` day without leading zero, `{weekday}`
/// weekday, `{month}` month name.
#[derive(Debug, Clone, PartialEq)]
pub struct Names {
    /// Starting from Sunday.
    pub days: [String; 7],
    pub days_short: [String; 7],
    pub months: [String; 12],
    pub date_short: String,
    pub date_long: String,
}

static NAMES: std::sync::RwLock<Option<Names>> = std::sync::RwLock::new(None);

/// Names for all following clock levels; `None`: built-in names (German/English).
pub fn set_names(n: Option<Names>) {
    if let Ok(mut g) = NAMES.write() {
        *g = n;
    }
}

pub fn format(t: &LocalTime, f: ClockFormat, de: bool) -> String {
    if let Ok(g) = NAMES.read()
        && let Some(n) = g.as_ref()
        && f != ClockFormat::WeekdayShortEn
    {
        let wd = (t.weekday % 7) as usize;
        let mo = (t.month.clamp(1, 12) - 1) as usize;
        let fill = |p: &str| {
            p.replace("{weekday}", &n.days[wd])
                .replace("{month}", &n.months[mo])
                .replace("{day}", &t.day.to_string())
                .replace("{d}", &format!("{:02}", t.day))
                .replace("{m}", &format!("{:02}", t.month))
                .replace("{y}", &t.year.to_string())
        };
        match f {
            ClockFormat::Weekday => return n.days[wd].clone(),
            ClockFormat::WeekdayShort => return n.days_short[wd].clone(),
            ClockFormat::DateLong => return fill(&n.date_long),
            ClockFormat::DateShort => return fill(&n.date_short),
            _ => {}
        }
    }
    let day = (if de { DAYS_DE } else { DAYS_EN })[(t.weekday % 7) as usize];
    let month = (if de { MONTHS_DE } else { MONTHS_EN })[(t.month.clamp(1, 12) - 1) as usize];
    match f {
        ClockFormat::Time => format!("{:02}:{:02}", t.hour, t.minute),
        ClockFormat::TimeSeconds => format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second),
        ClockFormat::Weekday => day.to_string(),
        ClockFormat::DateIso => format!("{}-{:02}-{:02}", t.year, t.month, t.day),
        ClockFormat::WeekdayShort => day.chars().take(if de { 2 } else { 3 }).collect(),
        ClockFormat::WeekdayShortEn => DAYS_EN[(t.weekday % 7) as usize][..3].to_string(),
        ClockFormat::Year => t.year.to_string(),
        ClockFormat::Month => format!("{:02}", t.month),
        ClockFormat::Day => format!("{:02}", t.day),
        ClockFormat::Hour => format!("{:02}", t.hour),
        ClockFormat::Minute => format!("{:02}", t.minute),
        ClockFormat::Hour12 => format!("{:02}", (t.hour + 11) % 12 + 1),
        ClockFormat::Second => format!("{:02}", t.second),
        ClockFormat::DateLong => {
            if de {
                format!("{day}, {}. {month}", t.day)
            } else {
                format!("{day}, {month} {}", t.day)
            }
        }
        ClockFormat::DateShort => {
            if de {
                format!("{:02}.{:02}.{}", t.day, t.month, t.year)
            } else {
                format!("{}-{:02}-{:02}", t.year, t.month, t.day)
            }
        }
    }
}

/// Current local time.
#[cfg(windows)]
pub fn now() -> LocalTime {
    let s = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    LocalTime {
        year: s.wYear,
        month: s.wMonth as u8,
        day: s.wDay as u8,
        weekday: s.wDayOfWeek as u8,
        hour: s.wHour as u8,
        minute: s.wMinute as u8,
        second: s.wSecond as u8,
    }
}

#[cfg(not(windows))]
pub fn now() -> LocalTime {
    LocalTime {
        year: 2026,
        month: 1,
        day: 1,
        weekday: 4,
        hour: 0,
        minute: 0,
        second: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_all_patterns() {
        let t = LocalTime {
            year: 2026,
            month: 11,
            day: 29,
            weekday: 0,
            hour: 9,
            minute: 5,
            second: 7,
        };
        assert_eq!(format(&t, ClockFormat::Time, true), "09:05");
        assert_eq!(format(&t, ClockFormat::TimeSeconds, true), "09:05:07");
        assert_eq!(format(&t, ClockFormat::Weekday, true), "Sonntag");
        assert_eq!(
            format(&t, ClockFormat::DateLong, true),
            "Sonntag, 29. November"
        );
        assert_eq!(
            format(&t, ClockFormat::DateLong, false),
            "Sunday, November 29"
        );
        assert_eq!(format(&t, ClockFormat::DateShort, true), "29.11.2026");
        assert_eq!(format(&t, ClockFormat::DateShort, false), "2026-11-29");
        assert_eq!(format(&t, ClockFormat::DateIso, true), "2026-11-29");
        assert_eq!(format(&t, ClockFormat::Year, true), "2026");
        assert_eq!(format(&t, ClockFormat::Month, true), "11");
        assert_eq!(format(&t, ClockFormat::Day, false), "29");
        assert_eq!(format(&t, ClockFormat::Hour, true), "09");
        assert_eq!(format(&t, ClockFormat::Minute, true), "05");
        assert_eq!(format(&t, ClockFormat::Hour12, true), "09");
        let noon = LocalTime { hour: 12, ..t };
        assert_eq!(format(&noon, ClockFormat::Hour12, true), "12");
        let midnight = LocalTime { hour: 0, ..t };
        assert_eq!(format(&midnight, ClockFormat::Hour12, true), "12");
        let evening = LocalTime { hour: 17, ..t };
        assert_eq!(format(&evening, ClockFormat::Hour12, true), "05");
        assert_eq!(format(&t, ClockFormat::WeekdayShortEn, true).len(), 3);
        assert_eq!(
            format(&t, ClockFormat::WeekdayShort, true).chars().count(),
            2
        );
    }
}
