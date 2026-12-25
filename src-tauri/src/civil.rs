//! Rechnen mit Kalenderdaten ohne Zeitzonen: UTC-Zeiten des Kerns
//! (`YYYY-MM-DDTHH:MM:SSZ`) und Ortszeiten ohne Zone (`YYYY-MM-DDTHH:MM:SS`).
//!
//! Zeitzonen rechnet der Kern nicht um: Ortszeiten gehen samt Zone an den
//! Anbieter, UTC-Zeiten für die lokale Kopie liefert die Oberfläche.

use serde::{Deserialize, Serialize};

/// Wochentag, geschrieben wie bei Graph (`monday` …), Montag zuerst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

/// Jetzt, in Sekunden seit 1970.
pub fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Tage seit 1970-01-01 → (Jahr, Monat 1–12, Tag 1–31) im gregorianischen Kalender.
/// Nach Howard Hinnant, „chrono-Compatible Low-Level Date Algorithms“.
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// (Jahr, Monat, Tag) → Tage seit 1970-01-01; Rückweg zu `civil_from_days`.
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `YYYY-MM-DD` → (Jahr, Monat, Tag), nur für gültige Tage.
pub fn parse_date(value: &str) -> Option<(i64, i64, i64)> {
    let b = value.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let year = value[..4].parse::<i64>().ok()?;
    let month = value[5..7].parse::<i64>().ok()?;
    let day = value[8..10].parse::<i64>().ok()?;
    if !value[..4].bytes().all(|c| c.is_ascii_digit())
        || !value[5..7].bytes().all(|c| c.is_ascii_digit())
        || !value[8..10].bytes().all(|c| c.is_ascii_digit())
        || !(1..=12).contains(&month)
        || day < 1
    {
        return None;
    }
    // Gibt es den Tag? Der Rückweg muss dasselbe Datum ergeben.
    (civil_from_days(days_from_civil(year, month, day)) == (year, month, day))
        .then_some((year, month, day))
}

/// Ortszeit ohne Zone `YYYY-MM-DDTHH:MM:SS` → Sekunden, als wäre sie UTC.
/// Taugt zum Vergleichen und Verschieben, nicht zum Umrechnen.
pub fn parse_wall(value: &str) -> Option<i64> {
    let (date, time) = value.split_once('T')?;
    let (y, m, d) = parse_date(date)?;
    let t = time.as_bytes();
    if t.len() != 8
        || t[2] != b':'
        || t[5] != b':'
        || !time
            .bytes()
            .enumerate()
            .all(|(i, c)| i == 2 || i == 5 || c.is_ascii_digit())
    {
        return None;
    }
    let hour = time[..2].parse::<i64>().ok()?;
    let minute = time[3..5].parse::<i64>().ok()?;
    let second = time[6..8].parse::<i64>().ok()?;
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some(days_from_civil(y, m, d) * 86_400 + hour * 3600 + minute * 60 + second)
}

/// Sekunden → `YYYY-MM-DDTHH:MM:SS` (ohne Zone).
pub fn format_wall(seconds: i64) -> String {
    let (y, m, d) = civil_from_days(seconds.div_euclid(86_400));
    let rest = seconds.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// UTC-Zeit des Kerns `YYYY-MM-DDTHH:MM:SSZ` → Sekunden seit 1970.
pub fn parse_utc(value: &str) -> Option<i64> {
    parse_wall(value.strip_suffix('Z')?)
}

/// Sekunden seit 1970 → `YYYY-MM-DDTHH:MM:SSZ`.
pub fn format_utc(seconds: i64) -> String {
    format!("{}Z", format_wall(seconds))
}

/// Wochentag eines Tags.
pub fn weekday(year: i64, month: i64, day: i64) -> Weekday {
    const DAYS: [Weekday; 7] = [
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
    ];
    DAYS[days_from_civil(year, month, day).rem_euclid(7) as usize]
}

/// Name einer Zeitzone wie `Europe/Berlin` oder `W. Europe Standard Time`;
/// nichts, was aus einer Angabe in der Anfrage ausbrechen könnte.
pub fn is_time_zone_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+' | ' ' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_days_to_dates_and_back() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        assert_eq!(civil_from_days(20_798), (2026, 12, 11));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        for days in [-800_000, -1, 0, 1, 19_782, 20_798, 2_000_000] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
    }

    #[test]
    fn parses_only_existing_dates_and_times() {
        assert_eq!(parse_date("2028-02-29"), Some((2028, 2, 29)));
        for bad in [
            "2027-02-29",
            "2026-13-01",
            "2026-12-32",
            "2026-1-01",
            "2026-12-0x",
            "",
        ] {
            assert_eq!(parse_date(bad), None, "{bad}");
        }
        assert!(parse_wall("2026-12-14T09:30:00").is_some());
        for bad in [
            "2026-12-14T24:00:00",
            "2026-12-14T09:30",
            "2026-12-14 09:30:00",
            "2026-12-14T09:3a:00",
        ] {
            assert_eq!(parse_wall(bad), None, "{bad}");
        }
        assert_eq!(parse_utc("2026-12-14T09:30:00"), None);
    }

    #[test]
    fn round_trips_times_across_months_and_years() {
        let t = parse_utc("2026-12-31T23:30:00Z").unwrap();
        assert_eq!(format_utc(t + 3600), "2027-01-01T00:30:00Z");
        let w = parse_wall("2028-02-28T23:00:00").unwrap();
        assert_eq!(format_wall(w + 7200), "2028-02-29T01:00:00");
    }

    #[test]
    fn knows_weekdays() {
        assert_eq!(weekday(1970, 1, 1), Weekday::Thursday);
        assert_eq!(weekday(2026, 12, 14), Weekday::Monday);
        assert_eq!(weekday(2027, 3, 28), Weekday::Sunday);
    }
}
