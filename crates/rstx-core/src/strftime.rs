// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Python's `time.strftime` in the C locale, for a time in UTC. The `date`
//! directive formats the time the host supplies with it.

const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTHS: [&str; 12] = [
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

/// A broken-down UTC time (C's `struct tm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tm {
    year: i64,
    /// 1 to 12.
    month: u32,
    /// 1 to 31.
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    /// 0 (Sunday) to 6.
    weekday: u32,
    /// 0 to 365.
    yearday: u32,
    timestamp: i64,
}

impl Tm {
    /// The UTC time `timestamp` seconds after the Unix epoch.
    fn from_timestamp(timestamp: i64) -> Tm {
        let days = timestamp.div_euclid(86_400);
        let secs = u32::try_from(timestamp.rem_euclid(86_400)).unwrap_or(0);
        let (year, month, day) = civil_from_days(days);
        let yearday = days - days_from_civil(year, 1, 1);
        Tm {
            year,
            month,
            day,
            hour: secs / 3600,
            minute: secs / 60 % 60,
            second: secs % 60,
            // 1970-01-01 was a Thursday.
            weekday: u32::try_from((days + 4).rem_euclid(7)).unwrap_or(0),
            yearday: u32::try_from(yearday).unwrap_or(0),
            timestamp,
        }
    }

    fn day_name(&self) -> &'static str {
        DAYS.get(self.weekday as usize).copied().unwrap_or_default()
    }

    fn month_name(&self) -> &'static str {
        MONTHS
            .get(self.month as usize - 1)
            .copied()
            .unwrap_or_default()
    }

    /// The ISO 8601 week-based year and week number (`%G`, `%V`).
    fn iso_week(&self) -> (i64, u32) {
        let monday_based = (self.weekday + 6) % 7;
        let week = (i64::from(self.yearday) - i64::from(monday_based) + 10) / 7;
        if week < 1 {
            let previous = self.year - 1;
            let dec31 = Tm::from_timestamp(days_from_civil(previous, 12, 31) * 86_400);
            return dec31.iso_week();
        }
        let days_in_year = if is_leap(self.year) { 366 } else { 365 };
        // The week belongs to the next year if its Thursday does.
        let thursday = i64::from(self.yearday) - i64::from(monday_based) + 3;
        if thursday >= days_in_year {
            return (self.year + 1, 1);
        }
        (self.year, u32::try_from(week).unwrap_or(0))
    }
}

fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// The days since the Unix epoch of a date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month = i64::from(month);
    let day_of_year =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date of a day since the Unix epoch (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = u32::try_from(day_of_year - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let month = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Formats the UTC time `timestamp` (seconds since the Unix epoch) like
/// Python's `time.strftime(format, time.gmtime(timestamp))` in the C locale
/// on glibc, with glibc's flags (`_`, `-`, `0`, `^`, `#`), field widths and
/// `E`/`O` modifiers. Unknown conversions are copied as they are.
pub(crate) fn strftime(format: &str, timestamp: i64) -> String {
    let tm = Tm::from_timestamp(timestamp);
    let mut out = String::new();
    let mut rest = format;
    while let Some(i) = rest.find('%') {
        out.push_str(rest.get(..i).unwrap_or_default());
        rest = rest.get(i..).unwrap_or_default();
        let (len, text) = conversion(rest, &tm);
        out.push_str(&text);
        rest = rest.get(len..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// A converted field before padding.
enum Field {
    /// A number, with its default width and padding character.
    Num(i64, usize, char),
    /// Text; `name` is true for names, which the `#` flag upper-cases
    /// (`%p` is lower-cased instead).
    Text(String, bool),
}

/// The conversion at the start of `spec` (which starts with `%`): its
/// length in bytes and its text.
fn conversion(spec: &str, tm: &Tm) -> (usize, String) {
    let body = spec.get(1..).unwrap_or_default();
    let flags = body.bytes().take_while(|b| b"_-0^#".contains(b)).count();
    let after_flags = body.get(flags..).unwrap_or_default();
    let digits = after_flags.bytes().take_while(u8::is_ascii_digit).count();
    let width: Option<usize> = after_flags.get(..digits).and_then(|w| w.parse().ok());
    let after_width = after_flags.get(digits..).unwrap_or_default();
    let modifier = usize::from(after_width.starts_with(['E', 'O']));
    let Some(c) = after_width.get(modifier..).and_then(|s| s.chars().next()) else {
        return (spec.len(), spec.to_owned());
    };
    let len = 1 + flags + digits + modifier + c.len_utf8();
    let Some(field) = field(c, tm) else {
        return (len, spec.get(..len).unwrap_or_default().to_owned());
    };
    let flags = body.get(..flags).unwrap_or_default();
    // The last padding flag wins.
    let pad_flag = flags.chars().rev().find(|f| matches!(f, '_' | '-' | '0'));
    let upper = flags.contains('^');
    let swap = flags.contains('#');
    let text = match field {
        Field::Num(value, default_width, default_pad) => {
            let pad = match pad_flag {
                Some('_') => ' ',
                Some('0') => '0',
                Some(_) if width.is_some() => ' ',
                _ => default_pad,
            };
            let width = match (width, pad_flag) {
                (Some(w), _) => w,
                (None, Some('-')) => 0,
                (None, _) => default_width,
            };
            pad_number(value, width, pad)
        }
        Field::Text(text, name) => {
            let text = if upper || (swap && name) {
                text.to_uppercase()
            } else if swap && c == 'p' {
                text.to_lowercase()
            } else {
                text
            };
            let pad = if pad_flag == Some('0') { '0' } else { ' ' };
            let fill = width.unwrap_or(0).saturating_sub(text.chars().count());
            std::iter::repeat_n(pad, fill).chain(text.chars()).collect()
        }
    };
    (len, text)
}

/// `value` padded on the left to `width` with `pad` (zeros go after the
/// sign).
fn pad_number(value: i64, width: usize, pad: char) -> String {
    let digits = value.unsigned_abs().to_string();
    let sign = if value < 0 { "-" } else { "" };
    let fill = width.saturating_sub(digits.len() + sign.len());
    let fill: String = std::iter::repeat_n(pad, fill).collect();
    if pad == '0' {
        format!("{sign}{fill}{digits}")
    } else {
        format!("{fill}{sign}{digits}")
    }
}

/// Conversion `%c` of `tm`; `None` for an unknown conversion.
fn field(c: char, tm: &Tm) -> Option<Field> {
    let num = |value: u32, width| Field::Num(i64::from(value), width, '0');
    let spaced = |value: u32| Field::Num(i64::from(value), 2, ' ');
    let text = |s: String| Field::Text(s, false);
    let hour12 = match tm.hour % 12 {
        0 => 12,
        h => h,
    };
    let am_pm = if tm.hour < 12 { "AM" } else { "PM" };
    let day_abbr = tm.day_name().get(..3).unwrap_or_default();
    let month_abbr = tm.month_name().get(..3).unwrap_or_default();
    let hms = format!("{:02}:{:02}:{:02}", tm.hour, tm.minute, tm.second);
    let mdy = format!(
        "{:02}/{:02}/{:02}",
        tm.month,
        tm.day,
        tm.year.rem_euclid(100)
    );
    Some(match c {
        'a' => Field::Text(day_abbr.into(), true),
        'A' => Field::Text(tm.day_name().into(), true),
        'b' | 'h' => Field::Text(month_abbr.into(), true),
        'B' => Field::Text(tm.month_name().into(), true),
        'c' => text(format!(
            "{day_abbr} {month_abbr} {:>2} {hms} {}",
            tm.day, tm.year
        )),
        'C' => Field::Num(tm.year.div_euclid(100), 1, '0'),
        'd' => num(tm.day, 2),
        'D' | 'x' => text(mdy),
        'e' => spaced(tm.day),
        'F' => text(format!("{}-{:02}-{:02}", tm.year, tm.month, tm.day)),
        'G' => Field::Num(tm.iso_week().0, 1, '0'),
        'g' => Field::Num(tm.iso_week().0.rem_euclid(100), 2, '0'),
        'H' => num(tm.hour, 2),
        'I' => num(hour12, 2),
        'j' => num(tm.yearday + 1, 3),
        'k' => spaced(tm.hour),
        'l' => spaced(hour12),
        'm' => num(tm.month, 2),
        'M' => num(tm.minute, 2),
        'n' => text("\n".into()),
        'p' => text(am_pm.into()),
        'P' => text(am_pm.to_ascii_lowercase()),
        'r' => text(format!(
            "{hour12:02}:{:02}:{:02} {am_pm}",
            tm.minute, tm.second
        )),
        'R' => text(format!("{:02}:{:02}", tm.hour, tm.minute)),
        's' => Field::Num(tm.timestamp, 1, '0'),
        'S' => num(tm.second, 2),
        't' => text("\t".into()),
        'T' | 'X' => text(hms),
        'u' => num((tm.weekday + 6) % 7 + 1, 1),
        'U' => num((tm.yearday + 7 - tm.weekday) / 7, 2),
        'V' => num(tm.iso_week().1, 2),
        'w' => num(tm.weekday, 1),
        'W' => num((tm.yearday + 7 - (tm.weekday + 6) % 7) / 7, 2),
        'y' => Field::Num(tm.year.rem_euclid(100), 2, '0'),
        'Y' => Field::Num(tm.year, 1, '0'),
        'z' => text("+0000".into()),
        'Z' => text("GMT".into()),
        '%' => text("%".into()),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-12-05 13:04:09 UTC, a Saturday.
    const T: i64 = 1_796_475_849;

    #[test]
    fn dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(civil_from_days(11_017), (2000, 3, 1));
        assert_eq!(strftime("%Y-%m-%d", 0), "1970-01-01");
        assert_eq!(strftime("%Y-%m-%d %H:%M:%S", -1), "1969-12-31 23:59:59");
    }

    #[test]
    fn conversions() {
        // Values checked against Python's time.strftime(f, time.gmtime(T)).
        assert_eq!(strftime("%Y-%m-%d", T), "2026-12-05");
        assert_eq!(strftime("%c", T), "Sat Dec  5 13:04:09 2026");
        assert_eq!(
            strftime("%a %A %b %B %h", T),
            "Sat Saturday Dec December Dec"
        );
        assert_eq!(
            strftime("%C %D %e %F %x", T),
            "20 12/05/26  5 2026-12-05 12/05/26"
        );
        assert_eq!(strftime("%H %I %j %k %l %p %P", T), "13 01 339 13  1 PM pm");
        assert_eq!(
            strftime("%r %R %T %X", T),
            "01:04:09 PM 13:04 13:04:09 13:04:09"
        );
        assert_eq!(strftime("%s", T), "1796475849");
        assert_eq!(strftime("%u %w %U %W %V %G %g", T), "6 6 48 48 49 2026 26");
        assert_eq!(strftime("%y %z %Z %% %q %", T), "26 +0000 GMT % %q %");
    }

    #[test]
    fn flags_and_widths() {
        let cases = [
            ("%_d", " 5"),
            ("%-m", "12"),
            ("%5d", "00005"),
            ("%_5d", "    5"),
            ("%-5d", "    5"),
            ("%05e", "00005"),
            ("%-e %0e", "5 05"),
            ("%10A", "  Saturday"),
            ("%010A", "00Saturday"),
            ("%^a %#a %#p %#Z %^B", "SAT SAT pm GMT DECEMBER"),
            ("%3Ey %Od %Ez", "026 05 +0000"),
            ("%E", "%E"),
            ("%5%", "    %"),
            ("%-j %_j", "339 339"),
            ("%^c", "SAT DEC  5 13:04:09 2026"),
            ("%8D %_3Y", "12/05/26 2026"),
        ];
        for (format, expected) in cases {
            assert_eq!(strftime(format, T), expected, "{format}");
        }
        // 0005-01-01, in ISO week 52 of the year 4.
        let year5 = days_from_civil(5, 1, 1) * 86_400;
        assert_eq!(strftime("%Y %G %C %y %a", year5), "5 4 0 05 Sat");
    }

    #[test]
    fn iso_weeks() {
        // 2021-01-01 (a Friday) is in week 53 of 2020.
        let jan1 = days_from_civil(2021, 1, 1) * 86_400;
        assert_eq!(strftime("%G-W%V-%u %U %W", jan1), "2020-W53-5 00 00");
        // 2024-12-30 (a Monday) is in week 1 of 2025.
        let dec30 = days_from_civil(2024, 12, 30) * 86_400;
        assert_eq!(strftime("%G-W%V-%u %U %W", dec30), "2025-W01-1 52 53");
    }
}
