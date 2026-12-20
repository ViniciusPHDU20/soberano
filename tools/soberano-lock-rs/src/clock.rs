//! Localized strftime-style formatting without pulling a locale crate.
//! Supports the tokens used by the lock screen: %Y %m %d %e %H %M %S %I %p %A %a %B %b %j %u %w %%.

use chrono::{DateTime, Datelike, Local, Timelike};

const WEEKDAYS_PT: [&str; 7] = [
    "domingo",
    "segunda-feira",
    "terça-feira",
    "quarta-feira",
    "quinta-feira",
    "sexta-feira",
    "sábado",
];
const WEEKDAYS_PT_SHORT: [&str; 7] = ["dom", "seg", "ter", "qua", "qui", "sex", "sáb"];
const MONTHS_PT: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];
const MONTHS_PT_SHORT: [&str; 12] = [
    "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
];

const WEEKDAYS_EN: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const WEEKDAYS_EN_SHORT: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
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
const MONTHS_EN_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub fn format_time(fmt: &str, locale: &str, now: DateTime<Local>) -> String {
    format_parts(fmt, locale, &Parts::from(now))
}

/// Components needed by the formatter, split out so tests can pin a date.
pub struct Parts {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub weekday_sun0: u32,
    pub ordinal: u32,
}

impl From<DateTime<Local>> for Parts {
    fn from(dt: DateTime<Local>) -> Self {
        Self {
            year: dt.year(),
            month: dt.month(),
            day: dt.day(),
            hour: dt.hour(),
            minute: dt.minute(),
            second: dt.second(),
            weekday_sun0: dt.weekday().num_days_from_sunday(),
            ordinal: dt.ordinal(),
        }
    }
}

pub fn format_parts(fmt: &str, locale: &str, p: &Parts) -> String {
    let pt = locale.to_ascii_lowercase().starts_with("pt");
    let mut out = String::with_capacity(fmt.len() + 16);
    let mut chars = fmt.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            out.push(ch);
            continue;
        }
        let Some(tok) = chars.next() else {
            out.push('%');
            break;
        };
        let wd = p.weekday_sun0 as usize % 7;
        let mo = (p.month as usize).saturating_sub(1) % 12;
        match tok {
            'Y' => out.push_str(&format!("{:04}", p.year)),
            'm' => out.push_str(&format!("{:02}", p.month)),
            'd' => out.push_str(&format!("{:02}", p.day)),
            'e' => out.push_str(&format!("{:2}", p.day)),
            'H' => out.push_str(&format!("{:02}", p.hour)),
            'M' => out.push_str(&format!("{:02}", p.minute)),
            'S' => out.push_str(&format!("{:02}", p.second)),
            'I' => {
                let h = p.hour % 12;
                out.push_str(&format!("{:02}", if h == 0 { 12 } else { h }));
            }
            'p' => out.push_str(if p.hour < 12 { "AM" } else { "PM" }),
            'A' => out.push_str(if pt { WEEKDAYS_PT[wd] } else { WEEKDAYS_EN[wd] }),
            'a' => out.push_str(if pt {
                WEEKDAYS_PT_SHORT[wd]
            } else {
                WEEKDAYS_EN_SHORT[wd]
            }),
            'B' => out.push_str(if pt { MONTHS_PT[mo] } else { MONTHS_EN[mo] }),
            'b' => out.push_str(if pt {
                MONTHS_PT_SHORT[mo]
            } else {
                MONTHS_EN_SHORT[mo]
            }),
            'j' => out.push_str(&format!("{:03}", p.ordinal)),
            'u' => {
                // ISO weekday: Monday = 1 .. Sunday = 7
                let iso = ((p.weekday_sun0 + 6) % 7) + 1;
                out.push_str(&iso.to_string());
            }
            'w' => out.push_str(&p.weekday_sun0.to_string()),
            '%' => out.push('%'),
            other => {
                out.push('%');
                out.push(other);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Parts {
        // Sunday, 2026-12-20 09:05:07
        Parts {
            year: 2026,
            month: 12,
            day: 20,
            hour: 9,
            minute: 5,
            second: 7,
            weekday_sun0: 0,
            ordinal: 354,
        }
    }

    #[test]
    fn pt_br_date() {
        let s = format_parts("%A, %d de %B", "pt_BR", &sample());
        assert_eq!(s, "domingo, 20 de dezembro");
    }

    #[test]
    fn en_date_and_time() {
        let s = format_parts("%a %b %e %H:%M:%S %Y", "en_US", &sample());
        assert_eq!(s, "Sun Dec 20 09:05:07 2026");
    }

    #[test]
    fn twelve_hour_and_percent() {
        assert_eq!(format_parts("%I:%M %p 100%%", "pt_BR", &sample()), "09:05 AM 100%");
    }
}
