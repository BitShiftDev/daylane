//! Client für Microsoft Graph und der Trait `Provider`, hinter dem später IMAP und CalDAV Platz finden.
//!
//! Die Sync-Engine kennt nur `Provider`. Graph-eigene Formate (JSON, Delta-Links,
//! Fehlercodes) bleiben in diesem Modul.

pub mod http;
pub mod json;
#[cfg(test)]
pub mod scripted;

use std::future::Future;
use std::time::Duration;

use crate::model::{
    Calendar, ComposeKind, Contact, ContactFields, ContactFolder, DraftContent, Event, EventBody,
    EventFields, EventResponse, FileInfo, MailFolder, Message, MessageBody, MessageFlags, Page,
    Recipient, Recurrence, RemoteAttachment, RemoteDraft, RemoteDraftContent, Schedule, TimeWindow,
    UploadProgress, ZonedTime,
};
use crate::texts;

/// Wartezeit bei Drosselung, wenn der Server keine `Retry-After`-Angabe macht.
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(10);

/// Warum ein Aufruf scheiterte. Der Anbieter übersetzt seine Codes selbst; der
/// Text in den Arten ohne eigenen Wortlaut ist, was er dazu meldet.
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// Der gespeicherte Abgleichstand gilt nicht mehr; der Bestand muss neu geladen werden.
    #[error("{}", texts::provider::sync_state_invalid())]
    Reset,
    /// Zu viele Anfragen; frühestens nach `retry_after` erneut versuchen.
    #[error("{}", texts::provider::throttled(*retry_after))]
    Throttled { retry_after: Duration },
    /// Der Anbieter erkennt die Anmeldung auch mit frischen Zugangsdaten nicht an.
    #[error("{0}")]
    Unauthorized(String),
    /// Dafür fehlt dem Konto die Berechtigung.
    #[error("{0}")]
    Forbidden(String),
    /// Das gibt es beim Anbieter nicht (mehr).
    #[error("{0}")]
    NotFound(String),
    /// Verträgt sich nicht mit dem, was schon da ist, etwa ein vergebener Name.
    #[error("{0}")]
    Conflict(String),
    /// Aus einem anderen Grund abgelehnt; dasselbe noch einmal zu schicken hilft nicht.
    #[error("{0}")]
    Rejected(String),
    /// Der Anbieter scheiterte an dieser einen Anfrage; andere können gelingen,
    /// und sie selbst vielleicht später.
    #[error("{0}")]
    Broken(String),
    /// Der Anbieter ist gerade für alles nicht zu erreichen.
    #[error("{0}")]
    Unavailable(String),
    /// Das bietet der Anbieter diesem Konto nicht an.
    #[error("{}", texts::provider::unsupported())]
    Unsupported,
    /// Das geteilte Postfach lässt sich nicht (mehr) öffnen, oder es gibt es nicht.
    #[error("{}", texts::mailboxes::no_access())]
    NoAccess,
    /// Unter dem Absender der Mail darf das Konto nicht senden.
    #[error("{}", texts::mailboxes::send_as_denied())]
    SendAsDenied,
    #[error("{}", texts::auth::invalid_response(.0))]
    InvalidResponse(String),
    /// Kein gültiges Token; meist ist eine neue Anmeldung nötig.
    #[error(transparent)]
    Auth(#[from] crate::auth::AuthError),
    #[error("{}", texts::auth::network(.0))]
    Network(String),
}

/// Quelle für Delta-Abgleiche.
///
/// `cursor` ist beim ersten Lauf `None`, danach unverändert der `Next`-Wert der
/// vorigen Seite bzw. des vorigen Laufs. Der Aufrufer interpretiert ihn nicht.
pub trait Provider: Sync {
    fn mail_folders_delta(
        &self,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<MailFolder>, ProviderError>> + Send;

    fn messages_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Message>, ProviderError>> + Send;

    /// ID eines Standardordners wie `inbox` oder `sentitems`; `None`, wenn es
    /// ihn im Postfach nicht gibt (z. B. kein Archiv).
    fn well_known_folder_id(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<Option<String>, ProviderError>> + Send;

    /// Text einer Mail; `None`, wenn es die Mail beim Anbieter nicht mehr gibt.
    fn message_body(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<MessageBody>, ProviderError>> + Send;

    /// Legt einen Entwurf an: neu oder als Antwort bzw. Weiterleitung zu
    /// `source_id`. Bei Antworten setzt der Anbieter Betreff, Empfänger und Zitat.
    /// `marker` kennzeichnet neue Entwürfe, damit `find_by_marker` sie nach
    /// einem Abbruch wiederfindet. Gibt die ID des Entwurfs zurück.
    fn create_draft(
        &self,
        kind: ComposeKind,
        source_id: Option<&str>,
        marker: &str,
    ) -> impl Future<Output = Result<String, ProviderError>> + Send;

    /// Entwürfe und verschickte Mails mit der Markierung `marker`.
    fn find_by_marker(
        &self,
        marker: &str,
    ) -> impl Future<Output = Result<Vec<RemoteDraft>, ProviderError>> + Send;

    /// Setzt Betreff, Empfänger, Text und Markierung eines Entwurfs. Dasselbe
    /// zweimal zu schicken ergibt denselben Entwurf. `false`, wenn es den
    /// Entwurf nicht mehr gibt.
    fn update_draft(
        &self,
        draft_id: &str,
        content: &DraftContent,
        marker: &str,
    ) -> impl Future<Output = Result<bool, ProviderError>> + Send;

    /// Verschickt einen Entwurf. `false`, wenn es den Entwurf nicht (mehr) gibt.
    fn send_draft(
        &self,
        draft_id: &str,
    ) -> impl Future<Output = Result<bool, ProviderError>> + Send;

    /// Löscht eine Mail oder einen Entwurf; fehlt sie schon, ist das kein Fehler.
    fn delete_message(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Eine Mail samt dem Ordner, in dem sie liegt. `None`, wenn es sie nicht
    /// mehr gibt.
    fn get_message(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<Message>, ProviderError>> + Send;

    /// Setzt „gelesen“ bzw. die Kennzeichnung einer Mail und gibt sie danach
    /// samt Ordner zurück. `None`, wenn es die Mail nicht mehr gibt.
    fn update_message(
        &self,
        message_id: &str,
        flags: &MessageFlags,
    ) -> impl Future<Output = Result<Option<Message>, ProviderError>> + Send;

    /// Verschiebt eine Mail in den Ordner `destination_id` und gibt sie dort
    /// zurück; ihre ID kann sich dabei ändern. `None`, wenn der Anbieter die
    /// Mail oder den Zielordner nicht (mehr) kennt.
    fn move_message(
        &self,
        message_id: &str,
        destination_id: &str,
    ) -> impl Future<Output = Result<Option<Message>, ProviderError>> + Send;

    /// Legt einen Mailordner an, unter `parent_id` oder ohne auf oberster
    /// Ebene, und gibt ihn zurück. `None`, wenn es den Elternordner nicht
    /// mehr gibt. Gleichnamige Geschwister lehnt der Anbieter mit 409 ab.
    fn create_mail_folder(
        &self,
        parent_id: Option<&str>,
        name: &str,
    ) -> impl Future<Output = Result<Option<MailFolder>, ProviderError>> + Send;

    /// Benennt einen Mailordner um und gibt ihn zurück. `None`, wenn es ihn
    /// nicht mehr gibt.
    fn rename_mail_folder(
        &self,
        folder_id: &str,
        name: &str,
    ) -> impl Future<Output = Result<Option<MailFolder>, ProviderError>> + Send;

    /// Verschiebt einen Mailordner samt Inhalt; seine ID bleibt. `destination_id`
    /// darf auch ein Standardname wie `msgfolderroot` sein. `None`, wenn es
    /// einen der beiden nicht mehr gibt.
    fn move_mail_folder(
        &self,
        folder_id: &str,
        destination_id: &str,
    ) -> impl Future<Output = Result<Option<MailFolder>, ProviderError>> + Send;

    /// Löscht einen Mailordner samt Inhalt; fehlt er schon, ist das kein Fehler.
    fn delete_mail_folder(
        &self,
        folder_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Betreff, Empfänger und Text eines Entwurfs, etwa um einen in Outlook
    /// angefangenen weiterzubearbeiten. `None`, wenn es ihn nicht mehr gibt.
    fn draft_content(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<RemoteDraftContent>, ProviderError>> + Send;

    /// Anhänge einer Mail ohne Inhalt. `None`, wenn es die Mail nicht mehr gibt.
    fn list_attachments(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<Vec<RemoteAttachment>>, ProviderError>> + Send;

    /// Inhalt eines Anhangs; bei angehängten Mails im MIME-Format.
    /// `None`, wenn es Mail oder Anhang nicht mehr gibt.
    fn attachment_content(
        &self,
        message_id: &str,
        attachment_id: &str,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, ProviderError>> + Send;

    /// Hängt eine kleine Datei (unter `SMALL_ATTACHMENT_LIMIT`) in einem Aufruf
    /// an einen Entwurf. Gibt die ID des Anhangs zurück; `None`, wenn es den
    /// Entwurf nicht mehr gibt.
    fn add_attachment(
        &self,
        draft_id: &str,
        file: FileInfo<'_>,
        content: &[u8],
    ) -> impl Future<Output = Result<Option<String>, ProviderError>> + Send;

    /// Beginnt den Upload einer großen Datei in Teilen und gibt die Adresse
    /// für die Teile zurück; `None`, wenn es den Entwurf nicht mehr gibt.
    fn create_upload_session(
        &self,
        draft_id: &str,
        file: FileInfo<'_>,
        size: u64,
    ) -> impl Future<Output = Result<Option<String>, ProviderError>> + Send;

    /// Schickt den Teil ab `offset` an die Adresse aus `create_upload_session`.
    fn upload_chunk(
        &self,
        upload_url: &str,
        offset: u64,
        total: u64,
        chunk: &[u8],
    ) -> impl Future<Output = Result<UploadProgress, ProviderError>> + Send;

    /// Entfernt einen Anhang von einem Entwurf; fehlt er schon, ist das kein Fehler.
    fn delete_attachment(
        &self,
        draft_id: &str,
        attachment_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Sucht im ganzen Postfach. Die Mails tragen den Ordner, in dem sie liegen.
    fn search_messages(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<Vec<Message>, ProviderError>> + Send;

    /// Alle Kalender des Kontos, vollständig; genau einer ist der Standardkalender.
    fn calendars(&self) -> impl Future<Output = Result<Vec<Calendar>, ProviderError>> + Send;

    /// Delta-Abgleich der Termine im Standardkalender im Zeitraum `window`.
    /// Graph bietet Delta nur für den Standardkalender; `calendar_id` ist
    /// seine ID und wird den Terminen mitgegeben. Mit `cursor` gilt der
    /// Zeitraum, mit dem der Abgleich begann.
    fn events_delta(
        &self,
        calendar_id: &str,
        window: &TimeWindow,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Event>, ProviderError>> + Send;

    /// Alle Termine eines Kalenders im Zeitraum `window`, ohne Delta. Die
    /// letzte Seite endet mit `Next::Done` und leerem Cursor.
    fn calendar_view(
        &self,
        calendar_id: &str,
        window: &TimeWindow,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Event>, ProviderError>> + Send;

    /// Legt einen Termin (mit `recurrence` eine Serie) im Kalender an und gibt
    /// ihn zurück, bei Serien die Vorlage. Mit derselben `transaction_id`
    /// entsteht auch bei einem zweiten Versuch nur ein Termin.
    fn create_event(
        &self,
        calendar_id: &str,
        fields: &EventFields,
        recurrence: Option<&Recurrence>,
        transaction_id: &str,
    ) -> impl Future<Output = Result<Event, ProviderError>> + Send;

    /// Ändert die gesetzten Felder eines Termins, Vorkommens oder einer Serie
    /// und gibt den Termin danach zurück. `None`, wenn es ihn nicht mehr gibt.
    fn update_event(
        &self,
        event_id: &str,
        calendar_id: &str,
        fields: &EventFields,
    ) -> impl Future<Output = Result<Option<Event>, ProviderError>> + Send;

    /// Löscht einen Termin, ein Vorkommen oder eine Serie; der Organisator
    /// sagt damit allen ab. Fehlt der Termin schon, ist das kein Fehler.
    fn delete_event(
        &self,
        event_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Antwortet auf eine Einladung. `false`, wenn es den Termin nicht mehr gibt.
    fn respond_to_event(
        &self,
        event_id: &str,
        response: EventResponse,
        comment: Option<&str>,
        send_response: bool,
    ) -> impl Future<Output = Result<bool, ProviderError>> + Send;

    /// Beginn und Ende eines Termins (etwa einer Serienvorlage) als Ortszeit
    /// in `time_zone`. `None`, wenn es ihn nicht mehr gibt.
    fn event_times(
        &self,
        event_id: &str,
        time_zone: &str,
    ) -> impl Future<Output = Result<Option<(ZonedTime, ZonedTime)>, ProviderError>> + Send;

    /// Beschreibung eines Termins, Vorkommens oder einer Serienvorlage, wie sie
    /// gerade beim Anbieter steht. `None`, wenn es den Termin nicht mehr gibt.
    fn event_body(
        &self,
        event_id: &str,
    ) -> impl Future<Output = Result<Option<EventBody>, ProviderError>> + Send;

    /// Alle Kontaktordner des Kontos, vollständig. Der Standardordner trägt
    /// `is_default`; lässt er sich nicht ermitteln (keine Unterordner, keine
    /// Kontakte), fehlt er.
    fn contact_folders(
        &self,
    ) -> impl Future<Output = Result<Vec<ContactFolder>, ProviderError>> + Send;

    /// Delta-Abgleich der Kontakte im Ordner `folder_id`.
    fn contacts_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Contact>, ProviderError>> + Send;

    /// Legt einen Kontakt an, im Ordner `folder_id` oder ohne im
    /// Standardordner, und gibt ihn zurück. `marker` kennzeichnet ihn, damit
    /// `find_contact_by_marker` ihn nach verlorener Antwort wiederfindet.
    fn create_contact(
        &self,
        folder_id: Option<&str>,
        fields: &ContactFields,
        marker: &str,
    ) -> impl Future<Output = Result<Contact, ProviderError>> + Send;

    /// Der Kontakt mit der Markierung `marker` im Ordner `folder_id` (ohne:
    /// im Standardordner), falls ein früherer Versuch ihn schon angelegt hat.
    fn find_contact_by_marker(
        &self,
        folder_id: Option<&str>,
        marker: &str,
    ) -> impl Future<Output = Result<Option<Contact>, ProviderError>> + Send;

    /// Ändert die gesetzten Felder eines Kontakts und gibt ihn danach zurück.
    /// `None`, wenn es ihn nicht mehr gibt.
    fn update_contact(
        &self,
        contact_id: &str,
        fields: &ContactFields,
    ) -> impl Future<Output = Result<Option<Contact>, ProviderError>> + Send;

    /// Löscht einen Kontakt (er landet in „Gelöschte Elemente“). Fehlt er
    /// schon, ist das kein Fehler.
    fn delete_contact(
        &self,
        contact_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Ein Kontakt, wie er beim Anbieter steht; `None`, wenn es ihn nicht gibt.
    fn get_contact(
        &self,
        contact_id: &str,
    ) -> impl Future<Output = Result<Option<Contact>, ProviderError>> + Send;

    /// Personen, mit denen das Konto zu tun hat (Graph: `/me/people`), die
    /// zu `query` passen; je Mailadresse ein Empfänger, relevanteste zuerst.
    fn search_people(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<Vec<Recipient>, ProviderError>> + Send;

    /// Belegte Zeiten der Adressen im Zeitraum `window`, soweit die
    /// jeweilige Person sie freigibt. Reihenfolge und
    /// Vollständigkeit sind nicht zugesichert.
    fn schedules(
        &self,
        addresses: &[String],
        window: &TimeWindow,
    ) -> impl Future<Output = Result<Vec<Schedule>, ProviderError>> + Send;
}

/// Dateien unter dieser Größe gehen in einem Aufruf an den Anbieter, größere
/// in Teilen. Graph nennt 3 MB als Grenze.
pub const SMALL_ATTACHMENT_LIMIT: u64 = 3_000_000;

/// Größte Datei, die Graph als Anhang annimmt.
pub const MAX_ATTACHMENT_SIZE: u64 = 150 * 1024 * 1024;

/// Größe der Teile beim Upload; Graph verlangt ein Vielfaches von 320 KiB.
pub const UPLOAD_CHUNK_SIZE: u64 = 12 * 320 * 1024;

/// Ordnet eine Fehlerantwort von Graph einem `ProviderError` zu.
///
/// `retry_after` ist der Wert des gleichnamigen Headers in Sekunden.
pub fn classify_error(status: u16, retry_after: Option<&str>, body: &str) -> ProviderError {
    let (code, message) = json::parse_error_body(body);
    let retry_after = retry_after
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs);
    let code_lower = code.to_ascii_lowercase();

    match status {
        410 => ProviderError::Reset,
        400 | 404 if code_lower.contains("syncstate") || code_lower == "resyncrequired" => {
            ProviderError::Reset
        }
        403 if code_lower == "errorsendasdenied" => ProviderError::SendAsDenied,
        429 => ProviderError::Throttled {
            retry_after: retry_after.unwrap_or(DEFAULT_RETRY_AFTER),
        },
        503 | 504 if retry_after.is_some() => ProviderError::Throttled {
            retry_after: retry_after.unwrap_or(DEFAULT_RETRY_AFTER),
        },
        _ => {
            let text = format!("HTTP {status} ({code}): {message}");
            match status {
                401 => ProviderError::Unauthorized(text),
                403 => ProviderError::Forbidden(text),
                404 => ProviderError::NotFound(text),
                409 => ProviderError::Conflict(text),
                502..=504 => ProviderError::Unavailable(text),
                // Mit 500 antwortet Graph auch bei einer einzelnen beschädigten Mail.
                408 | 500.. => ProviderError::Broken(text),
                _ => ProviderError::Rejected(text),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::tests_support::in_english;

    #[test]
    fn gone_means_reset() {
        assert!(matches!(
            classify_error(410, None, ""),
            ProviderError::Reset
        ));
    }

    #[test]
    fn invalid_sync_state_means_reset() {
        let body =
            r#"{"error":{"code":"SyncStateNotFound","message":"The sync state is invalid."}}"#;
        assert!(matches!(
            classify_error(400, None, body),
            ProviderError::Reset
        ));
    }

    #[test]
    fn throttling_uses_retry_after() {
        match classify_error(429, Some("7"), "") {
            ProviderError::Throttled { retry_after } => {
                assert_eq!(retry_after, Duration::from_secs(7))
            }
            other => panic!("erwartet Throttled, war {other:?}"),
        }
    }

    #[test]
    fn throttling_without_header_uses_default() {
        match classify_error(429, None, "") {
            ProviderError::Throttled { retry_after } => {
                assert_eq!(retry_after, DEFAULT_RETRY_AFTER)
            }
            other => panic!("erwartet Throttled, war {other:?}"),
        }
    }

    #[test]
    fn other_errors_keep_code_and_message() {
        let body = r#"{"error":{"code":"ErrorAccessDenied","message":"Access is denied."}}"#;
        match classify_error(403, None, body) {
            ProviderError::Forbidden(text) => {
                assert_eq!(text, "HTTP 403 (ErrorAccessDenied): Access is denied.");
            }
            other => panic!("erwartet Forbidden, war {other:?}"),
        }
    }

    #[test]
    fn every_status_has_a_kind() {
        use ProviderError::*;
        let kind = |status| classify_error(status, None, "");
        assert!(matches!(kind(401), Unauthorized(_)));
        assert!(matches!(kind(404), NotFound(_)));
        assert!(matches!(kind(409), Conflict(_)));
        for status in [302, 400, 405, 412, 422] {
            assert!(matches!(kind(status), Rejected(_)), "{status}");
        }
        for status in [408, 500, 501, 507] {
            assert!(matches!(kind(status), Broken(_)), "{status}");
        }
        for status in [502, 503, 504] {
            assert!(matches!(kind(status), Unavailable(_)), "{status}");
        }
    }

    #[test]
    fn errors_speak_the_language_of_the_app_but_not_those_from_microsoft() {
        let from_microsoft = classify_error(
            403,
            None,
            r#"{"error":{"code":"ErrorAccessDenied","message":"Zugriff verweigert."}}"#,
        );
        let invalid = json::parse_message(r#"{"id":"m-1"}"#).unwrap_err();
        assert_eq!(invalid.to_string(), "Unerwartete Antwort: Mail ohne Ordner");

        let _english = in_english();
        assert_eq!(
            from_microsoft.to_string(),
            "HTTP 403 (ErrorAccessDenied): Zugriff verweigert."
        );
        let invalid = json::parse_message(r#"{"id":"m-1"}"#).unwrap_err();
        assert_eq!(
            invalid.to_string(),
            "Unexpected response: Message without a folder"
        );
        assert_eq!(
            classify_error(429, Some("7"), "").to_string(),
            "Slowed down by the server, trying again in 7s"
        );
        assert_eq!(
            ProviderError::Network("offline".into()).to_string(),
            "Network error: offline"
        );
    }
}
