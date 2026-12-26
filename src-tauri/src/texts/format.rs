//! Uhrzeiten, Daten und Aufzählungen auf Englisch, in der Region aus
//! `language.rs`. Das Gegenstück zu `src/app/texts/format.ts`: Dort kennt der
//! Browser alle Regionen, hier genügen die Angaben, die Benachrichtigungen
//! brauchen. Sie stammen aus CLDR 48 und ergeben dasselbe wie `Intl` mit
//! `en-<Region>`. Auf Deutsch steht das Format fest in den Texten.

use jiff::civil::{Date, Weekday};

use super::region;

/// Diese Regionen schreiben Uhrzeiten auf Englisch mit 24 Stunden.
const HOURS_24: &[&str] = &[
    "AI", "AT", "BE", "BI", "BW", "BZ", "CC", "CH", "CK", "CM", "CX", "CZ", "DE", "DG", "DK", "EE",
    "ES", "FI", "FK", "FR", "GB", "GE", "GG", "GI", "GS", "HU", "ID", "IE", "IL", "IM", "IO", "IT",
    "JE", "JP", "KE", "LT", "LV", "MG", "MS", "MT", "MU", "MV", "NF", "NG", "NL", "NO", "NR", "NU",
    "PL", "PN", "PT", "RO", "RW", "SC", "SE", "SH", "SI", "SK", "SX", "TK", "TV", "TZ", "UA", "UG",
    "ZA", "ZW",
];

/// Diese schreiben Uhrzeiten mit „am“ und „pm“, alles andere wie in Großbritannien.
const BRITISH_WITH_PERIOD: &[&str] = &[
    "AG", "AU", "BB", "BM", "BS", "CY", "DM", "ER", "FJ", "FM", "GD", "GH", "GM", "GY", "HK", "IN",
    "JM", "KI", "KN", "KY", "LC", "LR", "LS", "MO", "MW", "MY", "NA", "NH", "NZ", "PG", "PK", "PW",
    "SB", "SD", "SG", "SL", "SS", "SZ", "TC", "TO", "TT", "VC", "VG", "VU", "WS", "ZM",
];

/// Schreibt wie Großbritannien: Tag vor Monat, „Sept“, kein Komma vor „and“.
/// Alle übrigen Regionen folgen den USA, bis auf einzelne Ausnahmen unten.
fn british(region: &str) -> bool {
    let japan_like = ["BI", "JP"].contains(&region);
    BRITISH_WITH_PERIOD.contains(&region) || HOURS_24.contains(&region) && !japan_like
}

/// Uhrzeit: `09:05`, in Regionen mit AM und PM `9:05 AM`.
pub fn clock(hour: i8, minute: i8) -> String {
    let region = region();
    let region = region.as_str();
    if HOURS_24.contains(&region) {
        let separator = if ["DK", "FI", "ID"].contains(&region) {
            '.'
        } else {
            ':'
        };
        return format!("{hour:02}{separator}{minute:02}");
    }
    let [am, pm] = match region {
        "CA" => ["a.m.", "p.m."],
        _ if british(region) => ["am", "pm"],
        _ => ["AM", "PM"],
    };
    let period = if hour < 12 { am } else { pm };
    let hour = match hour % 12 {
        0 => 12,
        hour => hour,
    };
    format!("{hour}:{minute:02} {period}")
}

/// Kurzes Datum mit Wochentag: `Thu 17 Dec`, `Thu, 17 Dec` oder `Thu, Dec 17`.
pub fn short_date(date: Date) -> String {
    let region = region();
    let region = region.as_str();
    let weekday = &weekday(date)[..3];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let day = match region {
        "BW" | "BZ" | "ZA" | "ZW" => format!("{:02}", date.day()),
        _ => date.day().to_string(),
    };
    let month = match (region, date.month()) {
        ("AU", 6) => "June",
        ("AU", 7) => "July",
        (_, 9) if british(region) => "Sept",
        (_, month) => MONTHS[month as usize - 1],
    };
    match region {
        "GB" => format!("{weekday} {day} {month}"),
        _ if british(region) || region == "AE" => format!("{weekday}, {day} {month}"),
        _ => format!("{weekday}, {month} {day}"),
    }
}

fn weekday(date: Date) -> &'static str {
    match date.weekday() {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    }
}

/// Ausgeschriebenes Datum: `Thursday, 17 December 2026` oder `Thursday, December 17, 2026`.
pub fn long_date(date: Date) -> String {
    let region = region();
    let region = region.as_str();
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
    let month = MONTHS[date.month() as usize - 1];
    let (weekday, day, year) = (weekday(date), date.day(), date.year());
    match region {
        "AU" | "IE" | "MV" => format!("{weekday} {day} {month} {year}"),
        _ if british(region) || region == "AE" => format!("{weekday}, {day} {month} {year}"),
        _ => format!("{weekday}, {month} {day}, {year}"),
    }
}

/// `A, B and C`, in den USA mit einem Komma vor dem „and“.
pub fn list(items: &[String]) -> String {
    let region = region();
    let serial_comma = region != "CA" && !british(&region);
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first, second] => format!("{first} and {second}"),
        [rest @ .., last] => {
            let comma = if serial_comma { "," } else { "" };
            format!("{}{comma} and {last}", rest.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::tests_support::in_english_of;

    #[test]
    fn times_follow_the_region() {
        for (region, morning, midnight, noon, evening) in [
            ("GB", "09:05", "00:00", "12:30", "21:05"),
            ("DE", "09:05", "00:00", "12:30", "21:05"),
            ("DK", "09.05", "00.00", "12.30", "21.05"),
            ("US", "9:05 AM", "12:00 AM", "12:30 PM", "9:05 PM"),
            ("AU", "9:05 am", "12:00 am", "12:30 pm", "9:05 pm"),
            ("CA", "9:05 a.m.", "12:00 a.m.", "12:30 p.m.", "9:05 p.m."),
        ] {
            let _english = in_english_of(region);
            let times = [clock(9, 5), clock(0, 0), clock(12, 30), clock(21, 5)];
            assert_eq!(times, [morning, midnight, noon, evening], "{region}");
        }
    }

    #[test]
    fn dates_follow_the_region() {
        let (december, september) = (Date::constant(2026, 12, 17), Date::constant(2026, 9, 6));
        for (region, in_december, in_september) in [
            ("GB", "Thu 17 Dec", "Sun 6 Sept"),
            ("IE", "Thu, 17 Dec", "Sun, 6 Sept"),
            ("AU", "Thu, 17 Dec", "Sun, 6 Sept"),
            ("US", "Thu, Dec 17", "Sun, Sep 6"),
            ("CA", "Thu, Dec 17", "Sun, Sep 6"),
            ("ZA", "Thu, 17 Dec", "Sun, 06 Sept"),
        ] {
            let _english = in_english_of(region);
            assert_eq!(short_date(december), in_december, "{region}");
            assert_eq!(short_date(september), in_september, "{region}");
        }
    }

    #[test]
    fn long_dates_follow_the_region() {
        let september = Date::constant(2026, 9, 6);
        for (region, expected) in [
            ("GB", "Sunday, 6 September 2026"),
            ("AE", "Sunday, 6 September 2026"),
            ("IE", "Sunday 6 September 2026"),
            ("US", "Sunday, September 6, 2026"),
            ("JP", "Sunday, September 6, 2026"),
        ] {
            let _english = in_english_of(region);
            assert_eq!(long_date(september), expected, "{region}");
        }
    }

    #[test]
    fn lists_end_with_and() {
        let names = ["A", "B", "C"].map(str::to_owned);
        let british = in_english_of("GB");
        assert_eq!(list(&names[..1]), "A");
        assert_eq!(list(&names[..2]), "A and B");
        assert_eq!(list(&names), "A, B and C");
        drop(british);
        let _american = in_english_of("US");
        assert_eq!(list(&names[..2]), "A and B");
        assert_eq!(list(&names), "A, B, and C");
    }
}
