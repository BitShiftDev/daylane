//! Technische Fehler im Gespräch mit dem Anbieter. Die meisten stehen hinter
//! „Unerwartete Antwort: “ (`auth::invalid_response`); was Microsoft selbst
//! meldet, bleibt unverändert.

use std::time::Duration;

use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

use super::language;
use super::notify::clock;
use super::smtp::quantity;
use crate::language::Language::{De, En};

pub fn sync_state_invalid() -> &'static str {
    match language() {
        De => "Abgleichstand ungültig, Neuabgleich nötig",
        En => "Sync state invalid, a full sync is needed",
    }
}

pub fn throttled(retry_after: Duration) -> String {
    match language() {
        De => format!("Vom Server gedrosselt, neuer Versuch in {retry_after:?}"),
        En => format!("Slowed down by the server, trying again in {retry_after:?}"),
    }
}

/// Gmail nimmt für heute keine Mails mehr zum Senden an.
pub fn send_limit(retry_after: Duration) -> String {
    let now = Timestamp::now().to_zoned_datetime(TimeZone::system());
    send_limit_from(&now, retry_after)
}

fn send_limit_from(now: &ZonedDateTime, retry_after: Duration) -> String {
    // Aufgerundet, damit es zur genannten Zeit wirklich weitergeht.
    let until = now.saturating_add(retry_after + Duration::from_secs(59));
    let clock = clock(until.hour(), until.minute());
    let today = until.date() == now.date();
    match (language(), today) {
        (De, true) => {
            format!("Gmail nimmt gerade keine weiteren Mails an. Ab {clock} geht es weiter.")
        }
        (De, false) => {
            format!("Gmail nimmt gerade keine weiteren Mails an. Morgen ab {clock} geht es weiter.")
        }
        (En, true) => {
            format!("Gmail isn’t accepting any more emails right now. Sending resumes at {clock}.")
        }
        (En, false) => format!(
            "Gmail isn’t accepting any more emails right now. Sending resumes tomorrow at {clock}."
        ),
    }
}

pub fn unsupported() -> &'static str {
    match language() {
        De => "Das bietet der Anbieter für dieses Konto nicht an",
        En => "The provider doesn’t offer this for this account",
    }
}

/// Trifft nur, wer Daylane mit einer eigenen Client-ID einrichtet.
pub fn gmail_api_disabled() -> &'static str {
    match language() {
        De => "Im Google-Cloud-Projekt dieser Client-ID ist die Gmail API nicht eingeschaltet",
        En => "The Gmail API isn’t enabled in the Google Cloud project of this client ID",
    }
}

// ---------- Antworten, mit denen Daylane nichts anfangen kann ----------

pub fn profile_without_address() -> &'static str {
    match language() {
        De => "Profil ohne Mailadresse",
        En => "Profile without an email address",
    }
}

pub fn no_labels() -> &'static str {
    match language() {
        De => "Postfach ohne Labels",
        En => "Mailbox without labels",
    }
}

pub fn no_mail_listed() -> &'static str {
    match language() {
        De => "Leere Liste, obwohl das Postfach Mails enthält",
        En => "Empty list although the mailbox contains messages",
    }
}

pub fn unreadable_mail() -> &'static str {
    match language() {
        De => "Mail nicht lesbar",
        En => "unreadable message",
    }
}

pub fn message_without_folder() -> &'static str {
    match language() {
        De => "Mail ohne Ordner",
        En => "Message without a folder",
    }
}

pub fn unknown_text_format(format: &str) -> String {
    match language() {
        De => format!("Unbekanntes Textformat: {format}"),
        En => format!("Unknown text format: {format}"),
    }
}

pub fn removed_without_id() -> &'static str {
    match language() {
        De => "@removed ohne id",
        En => "@removed without id",
    }
}

pub fn page_without_link() -> &'static str {
    match language() {
        De => "Seite ohne @odata.nextLink und @odata.deltaLink",
        En => "Page without @odata.nextLink and @odata.deltaLink",
    }
}

pub fn unknown_auto_reply(status: &str) -> String {
    match language() {
        De => format!("Unbekannter Stand der Abwesenheitsnotiz: {status}"),
        En => format!("Unknown status of the automatic reply: {status}"),
    }
}

pub fn not_utc(time_zone: &str) -> String {
    match language() {
        De => format!("Zeit nicht in UTC: {time_zone}"),
        En => format!("Time not in UTC: {time_zone}"),
    }
}

pub fn invalid_time(value: &str) -> String {
    match language() {
        De => format!("Ungültige Zeitangabe: {value}"),
        En => format!("Invalid time: {value}"),
    }
}

pub fn invalid_time_zone(time_zone: &str) -> String {
    match language() {
        De => format!("Ungültige Zeitzone: {time_zone}"),
        En => format!("Invalid time zone: {time_zone}"),
    }
}

pub fn series_start_unreadable(value: &str) -> String {
    match language() {
        De => format!("Beginn der Serie unlesbar: {value}"),
        En => format!("Start of the series could not be read: {value}"),
    }
}

pub fn foreign_link(origin: &str) -> String {
    match language() {
        De => format!("Link zeigt auf fremde Adresse: {origin}"),
        En => format!("Link points to an unexpected address: {origin}"),
    }
}

pub fn invalid_link(reason: &str) -> String {
    match language() {
        De => format!("Link ungültig: {reason}"),
        En => format!("Invalid link: {reason}"),
    }
}

// ---------- Senden und Hochladen ----------

/// `size` und `limit` in Bytes.
pub fn over_gmail_limit(size: u64, limit: u64) -> String {
    let size = quantity(size, u64::div_ceil);
    let limit = quantity(limit, |bytes, unit| bytes / unit);
    match language() {
        De => format!(
            "Die Mail ist mit {size} zu groß, Gmail nimmt höchstens {limit} an. Anhänge wachsen \
             beim Senden um gut ein Drittel."
        ),
        En => format!(
            "At {size}, the message is too large. Gmail accepts {limit} at most. Attachments \
             grow by about a third when sent."
        ),
    }
}

/// Gmail lehnt ab, ohne seine Grenze zu nennen.
pub fn too_large_for_gmail() -> &'static str {
    match language() {
        De => "Die Mail ist für dieses Gmail-Konto zu groß",
        En => "The message is too large for this Gmail account",
    }
}

pub fn reply_without_source() -> &'static str {
    match language() {
        De => "Antwort ohne Bezugsmail",
        En => "Reply without an original message",
    }
}

pub fn create_without_content() -> &'static str {
    match language() {
        De => "Anlegen ohne Inhalt",
        En => "Creation without content",
    }
}

pub fn change_without_content() -> &'static str {
    match language() {
        De => "Änderung ohne Inhalt",
        En => "Change without content",
    }
}

pub fn upload_not_encrypted() -> &'static str {
    match language() {
        De => "Upload-Adresse ohne verschlüsselte Verbindung",
        En => "Upload address without an encrypted connection",
    }
}

pub fn upload_out_of_range() -> &'static str {
    match language() {
        De => "Teil außerhalb der Datei",
        En => "Part outside the file",
    }
}

pub fn upload_without_range() -> &'static str {
    match language() {
        De => "Upload ohne nächsten Bereich",
        En => "Upload without a next range",
    }
}

pub fn upload_past_end() -> &'static str {
    match language() {
        De => "Anbieter erwartet mehr, als die Datei enthält",
        En => "The provider expects more than the file contains",
    }
}

pub fn upload_stuck() -> &'static str {
    match language() {
        De => "Upload kommt nicht voran",
        En => "The upload isn’t making any progress",
    }
}

pub fn upload_without_id() -> &'static str {
    match language() {
        De => "Anhang ohne ID hochgeladen",
        En => "Attachment uploaded without an ID",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::tests_support::in_english_of;

    #[test]
    fn a_sending_limit_says_when_it_goes_on() {
        let now: Timestamp = "2026-12-25T21:10:30Z".parse().unwrap();
        let now = now.to_zoned_datetime(TimeZone::UTC);
        let text = |secs| send_limit_from(&now, Duration::from_secs(secs));
        let stopped = "Gmail nimmt gerade keine weiteren Mails an.";
        assert_eq!(text(3_600), format!("{stopped} Ab 22:11 geht es weiter."));
        assert_eq!(
            text(7 * 3_600 - 30),
            format!("{stopped} Morgen ab 04:10 geht es weiter.")
        );
        let _english = in_english_of("US");
        let stopped = "Gmail isn’t accepting any more emails right now.";
        assert_eq!(
            text(3_600),
            format!("{stopped} Sending resumes at 10:11 PM.")
        );
        assert_eq!(
            text(7 * 3_600),
            format!("{stopped} Sending resumes tomorrow at 4:11 AM.")
        );
    }
}
