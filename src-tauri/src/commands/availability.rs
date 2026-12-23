//! Zeiten der Teilnehmenden: Wer ist wann belegt, während ein Termin entsteht.
//!
//! Fragt bei jedem Aufruf den Anbieter und speichert nichts. Die Oberfläche
//! bekommt nur Zeiten und Status, nie Titel oder Orte fremder Termine.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use tauri::State;

use super::calendar::utc_seconds;
use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::civil::parse_utc;
use crate::graph::{Provider, ProviderError};
use crate::model::{BusyTime, Schedule, TimeWindow};
use crate::sync::outbox::is_plausible_address;

/// So viele Adressen beantwortet ein Aufruf höchstens.
const MAX_ADDRESSES: usize = 100;
/// Graph verlangt weniger als 62 Tage.
const MAX_SECONDS: i64 = 61 * 86_400;

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttendeeTimes {
    /// Adresse, wie angefragt.
    address: String,
    /// Belegte Zeiten; `None`, wenn der Anbieter sie nicht zeigt.
    busy: Option<Vec<BusyTime>>,
}

/// Belegte Zeiten der Adressen in `[start, end)`, eine Antwort je Adresse in
/// der angefragten Reihenfolge. `start` und `end` sind UTC-Zeiten nach ISO 8601.
#[tauri::command]
pub async fn attendee_times(
    state: State<'_, AppState>,
    account_id: String,
    addresses: Vec<String>,
    start: String,
    end: String,
) -> CommandResult<Vec<AttendeeTimes>> {
    let account = state.account(&account_id)?;
    let addresses = checked_addresses(addresses)?;
    let window = checked_window(&start, &end)?;
    if addresses.is_empty() {
        return Ok(Vec::new());
    }
    let found = account
        .graph()?
        .schedules(&addresses, &window)
        .await
        .map_err(refusal)?;
    Ok(in_order(addresses, found))
}

/// Ohne Doppelte (Groß- und Kleinschreibung egal).
fn checked_addresses(addresses: Vec<String>) -> CommandResult<Vec<String>> {
    if addresses.len() > MAX_ADDRESSES {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            format!("Zeiten gibt es für höchstens {MAX_ADDRESSES} Personen auf einmal."),
        ));
    }
    if let Some(bad) = addresses.iter().find(|a| !is_plausible_address(Some(a))) {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            format!("Keine gültige Mailadresse: {bad}"),
        ));
    }
    let mut seen = HashSet::new();
    Ok(addresses
        .into_iter()
        .filter(|a| seen.insert(a.to_lowercase()))
        .collect())
}

fn checked_window(start: &str, end: &str) -> CommandResult<TimeWindow> {
    let window = utc_seconds(start)
        .zip(utc_seconds(end))
        .map(|(start, end)| TimeWindow { start, end });
    window
        .filter(|w| {
            parse_utc(&w.start)
                .zip(parse_utc(&w.end))
                .is_some_and(|(s, e)| s < e && e - s <= MAX_SECONDS)
        })
        .ok_or_else(|| {
            CommandError::new(
                ErrorKind::Invalid,
                "Zeitraum muss in UTC angegeben und kürzer als 62 Tage sein",
            )
        })
}

/// Lehnt Graph die ganze Abfrage ab, liegt das am Konto: Private
/// Microsoft-Konten kennen sie nicht.
fn refusal(e: ProviderError) -> CommandError {
    match e {
        ProviderError::Http {
            status: 400 | 403 | 404 | 405,
            ..
        } => CommandError::new(
            ErrorKind::Denied,
            "Microsoft gibt für dieses Konto keine Zeiten anderer heraus. \
             Mit privaten Microsoft-Konten geht das nicht.",
        ),
        other => other.into(),
    }
}

fn in_order(addresses: Vec<String>, found: Vec<Schedule>) -> Vec<AttendeeTimes> {
    let mut found: HashMap<String, Option<Vec<BusyTime>>> = found
        .into_iter()
        .map(|s| (s.address.to_lowercase(), s.busy))
        .collect();
    addresses
        .into_iter()
        .map(|address| AttendeeTimes {
            busy: found.remove(&address.to_lowercase()).flatten(),
            address,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_every_address_once_in_order() {
        let asked = [
            "Jana@example.org",
            "extern@kunde.example",
            "jana@example.org",
        ];
        let addresses = checked_addresses(asked.map(str::to_owned).to_vec()).unwrap();
        let found = vec![Schedule {
            address: "jana@EXAMPLE.org".into(),
            busy: Some(Vec::new()),
        }];
        let times = in_order(addresses, found);
        assert_eq!(times.len(), 2);
        assert_eq!(times[0].address, "Jana@example.org");
        assert_eq!(times[0].busy, Some(Vec::new()));
        // Fehlt eine Antwort, ist das nicht „frei“.
        assert_eq!(times[1].busy, None);
    }

    #[test]
    fn rejects_bad_addresses_and_windows() {
        assert!(checked_addresses(vec!["jana".into()]).is_err());
        assert!(checked_addresses(vec!["a@example.org".into(); 101]).is_err());
        let start = "2027-04-05T00:00:00.000Z";
        assert_eq!(
            checked_window(start, "2027-06-05T00:00:00.000Z").unwrap(),
            TimeWindow {
                start: "2027-04-05T00:00:00Z".into(),
                end: "2027-06-05T00:00:00Z".into(),
            }
        );
        for end in [
            start,
            "2027-04-04T00:00:00Z",
            "2027-06-06T00:00:00Z",
            "morgen",
        ] {
            assert!(checked_window(start, end).is_err(), "{end}");
        }
    }

    #[test]
    fn explains_accounts_without_schedules_but_not_other_errors() {
        let http = |status| ProviderError::Http {
            status,
            code: "x".into(),
            message: "y".into(),
        };
        assert_eq!(refusal(http(403)).kind, ErrorKind::Denied);
        assert_eq!(refusal(http(500)).kind, ErrorKind::Other);
        assert_eq!(
            refusal(ProviderError::Network("weg".into())).kind,
            ErrorKind::Network
        );
    }
}
