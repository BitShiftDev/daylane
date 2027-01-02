//! Anbieterunabhängiges Datenmodell, das Provider liefern und die Datenbank speichert.
//!
//! Inhaltsfelder sind `Option`, weil Delta-Antworten bei Änderungen nur einen Teil
//! der Felder enthalten dürfen. `None` heißt „nicht geliefert“, nicht „leer“.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::civil::Weekday;

/// Angemeldetes Konto beim Anbieter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// Unveränderliche Benutzer-ID beim Anbieter.
    pub id: String,
    pub email: String,
    pub display_name: Option<String>,
}

/// Wo das Postfach eines IMAP-Kontos liegt und mit welchem Namen es sich anmeldet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailServer {
    pub host: String,
    pub port: u16,
    pub user: String,
}

/// Wie eine Verbindung zum Senden verschlüsselt wird. Ohne geht es nicht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Encryption {
    /// Ab dem ersten Byte, üblich auf Port 465.
    Tls,
    /// Nach einer unverschlüsselten Begrüßung, üblich auf Port 587.
    StartTls,
}

/// Worüber ein IMAP-Konto sendet (SMTP). Das Passwort ist dasselbe wie beim Postfach.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutgoingServer {
    pub host: String,
    pub port: u16,
    pub encryption: Encryption,
    pub user: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipient {
    pub name: Option<String>,
    pub address: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailFolder {
    pub id: String,
    pub parent_id: Option<String>,
    pub display_name: Option<String>,
    pub is_hidden: Option<bool>,
    pub child_count: Option<i64>,
    pub total_count: Option<i64>,
    pub unread_count: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    pub id: String,
    /// Ordner, in dem die Mail laut dem abgleichenden Bestand liegt.
    pub folder_id: String,
    pub conversation_id: Option<String>,
    pub internet_message_id: Option<String>,
    pub subject: Option<String>,
    pub body_preview: Option<String>,
    pub from: Option<Recipient>,
    pub to_recipients: Option<Vec<Recipient>>,
    pub cc_recipients: Option<Vec<Recipient>>,
    pub received_at: Option<String>,
    pub sent_at: Option<String>,
    pub is_read: Option<bool>,
    pub is_draft: Option<bool>,
    pub has_attachments: Option<bool>,
    pub importance: Option<String>,
    pub flag_status: Option<String>,
    pub categories: Option<Vec<String>>,
    /// IDs aller Labels bei Gmail, auch derer von Gmail selbst. Aus der Datenbank kommen sie
    /// hier nicht mit.
    pub labels: Option<Vec<String>>,
}

/// Dieselbe Kategorie? Outlook unterscheidet nicht nach Groß- und Kleinschreibung.
pub fn same_category(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

pub fn has_category(categories: Option<&[String]>, category: &str) -> bool {
    categories
        .unwrap_or_default()
        .iter()
        .any(|c| same_category(c, category))
}

/// Kategorien nach dem Ergänzen von `add` und dem Entfernen von `remove`.
pub fn change_categories(current: &[String], add: &[String], remove: &[String]) -> Vec<String> {
    let mut result: Vec<String> = current
        .iter()
        .filter(|c| !has_category(Some(remove), c))
        .cloned()
        .collect();
    for category in add {
        if !has_category(Some(&result), category) {
            result.push(category.trim().to_owned());
        }
    }
    result
}

/// Format eines Mailtexts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BodyType {
    Html,
    Text,
}

impl BodyType {
    pub fn as_str(self) -> &'static str {
        match self {
            BodyType::Html => "html",
            BodyType::Text => "text",
        }
    }

    /// Liest `html` oder `text` ohne Rücksicht auf Groß- und Kleinschreibung.
    pub fn parse(value: &str) -> Option<Self> {
        if value.eq_ignore_ascii_case("html") {
            Some(BodyType::Html)
        } else if value.eq_ignore_ascii_case("text") {
            Some(BodyType::Text)
        } else {
            None
        }
    }
}

/// Text einer Mail, unverändert vom Anbieter. HTML ist nicht bereinigt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageBody {
    pub content_type: BodyType,
    pub content: String,
}

/// Eine Änderung aus einer Delta-Antwort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change<T> {
    Upsert(T),
    /// Ein älterer Eintrag, den der Abgleich erst jetzt nachholt. Er fehlte nur lokal und gilt
    /// deshalb nicht als neu.
    Older(T),
    Removed {
        id: String,
    },
}

/// Wie es nach einer Seite weitergeht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// Weitere Seiten dieses Laufs; der Cursor wird unverändert zurückgegeben.
    More(String),
    /// Lauf vollständig; der Cursor startet den nächsten Lauf.
    Done(String),
    /// Der Lauf endet hier, aber ältere Einträge fehlen noch; der Cursor startet den
    /// nächsten Lauf, der sie nachholt.
    Later(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    pub changes: Vec<Change<T>>,
    pub next: Next,
}

/// Was ein Abgleich des ganzen Postfachs geändert hat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailboxChanges {
    /// Angelegte, geänderte und entfernte Mails.
    pub changed: usize,
    /// Mails, die neu im Posteingang liegen, die neuesten zuerst.
    pub new_in_inbox: Vec<String>,
}

impl MailboxChanges {
    pub fn is_empty(&self) -> bool {
        self.changed == 0 && self.new_in_inbox.is_empty()
    }
}

/// Art einer ausgehenden Mail. Antworten und Weiterleitungen beziehen sich auf
/// eine vorhandene Mail; der Anbieter setzt dann Betreff, Zitat und Verweise
/// (`In-Reply-To`) und übernimmt bei Weiterleitungen die Anhänge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ComposeKind {
    New,
    Reply,
    ReplyAll,
    Forward,
}

impl ComposeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ComposeKind::New => "new",
            ComposeKind::Reply => "reply",
            ComposeKind::ReplyAll => "replyAll",
            ComposeKind::Forward => "forward",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "new" => Some(ComposeKind::New),
            "reply" => Some(ComposeKind::Reply),
            "replyAll" => Some(ComposeKind::ReplyAll),
            "forward" => Some(ComposeKind::Forward),
            _ => None,
        }
    }
}

/// Inhalt einer ausgehenden Mail, wie ihn der Entwurf beim Anbieter bekommt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftContent {
    pub subject: String,
    pub to: Vec<Recipient>,
    pub cc: Vec<Recipient>,
    pub bcc: Vec<Recipient>,
    /// Vollständiger HTML-Text, bei Antworten samt Zitat.
    pub body_html: String,
}

/// Ein Entwurf beim Anbieter, gefunden über die Markierung der Outbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteDraft {
    pub id: String,
    /// `false`, wenn die Mail schon verschickt ist (Kopie in den Gesendeten).
    pub is_draft: bool,
}

/// Art eines Anhangs beim Anbieter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AttachmentKind {
    /// Eine Datei.
    File,
    /// Eine angehängte Mail oder ein Termin; wird als `.eml` gespeichert.
    Item,
    /// Ein Link auf eine Datei in der Cloud; nicht herunterladbar.
    Reference,
}

/// Angaben zu einer Datei, die an einen Entwurf kommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileInfo<'a> {
    pub name: &'a str,
    pub content_type: &'a str,
    /// Bild im Mailtext, der mit `cid:` darauf verweist; `None` bei gewöhnlichen Anhängen.
    pub content_id: Option<&'a str>,
}

/// Eine Datei samt Inhalt, wie sie an einer Mail hängt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachedFile {
    pub name: String,
    pub media_type: String,
    /// Bei einem Bild, das der Text mit `cid:` zeigt.
    pub content_id: Option<String>,
    pub content: Vec<u8>,
}

/// Ein Anhang einer Mail beim Anbieter, ohne Inhalt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAttachment {
    pub id: String,
    pub name: String,
    pub content_type: Option<String>,
    /// Größe laut Anbieter in Bytes; bei Dateien etwas größer als der Inhalt.
    pub size: i64,
    /// Als eingebettet markiert; ob der Text ihn wirklich zeigt, sagt `inline`.
    pub is_inline: bool,
    /// Name, unter dem der Text mit `cid:` auf den Anhang verweist.
    #[serde(skip)]
    pub content_id: Option<String>,
    pub kind: AttachmentKind,
}

/// Fortschritt eines Uploads in Teilen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadProgress {
    /// Der Anbieter erwartet den nächsten Teil ab diesem Byte.
    More { next_offset: u64 },
    /// Vollständig; die ID des Anhangs, falls der Anbieter sie nennt.
    Done { attachment_id: Option<String> },
}

/// Inhalt eines Entwurfs beim Anbieter, etwa eines in Outlook angefangenen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteDraftContent {
    pub subject: Option<String>,
    pub to: Vec<Recipient>,
    pub cc: Vec<Recipient>,
    pub bcc: Vec<Recipient>,
    pub body: MessageBody,
    pub is_draft: bool,
    /// Alles Übrige, wenn der Anbieter jeden Stand als neue Mail bekommt. `None`: Anhänge
    /// und Verweise bleiben am Entwurf beim Anbieter.
    pub rest: Option<DraftRest>,
}

/// Was außer Kopf und Text zu einem Entwurf gehört.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DraftRest {
    pub files: Vec<AttachedFile>,
    pub answers: Answers,
    /// Nur bei Gmail.
    pub gmail: Option<GmailDraft>,
}

/// Was Gmail zu einem Entwurf außerhalb der Mail führt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GmailDraft {
    /// `None`, wenn es den Entwurf so schon nicht mehr gibt.
    pub id: Option<String>,
    pub thread: Option<GmailThread>,
    pub trace: Option<GmailTrace>,
}

/// Eine Unterhaltung bei Gmail. Mit einem anderen Betreff beginnt dort eine neue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmailThread {
    pub id: String,
    pub subject: String,
}

/// Woran sich zeigt, ob eine Mail aus ihrem Entwurf bei Gmail heraus hinausging, von hier oder im
/// Browser. Gilt für den Stand, der dort zuletzt lag oder gerade dorthin unterwegs ist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailTrace {
    /// Stand des Postfachs, bevor Daylane den Entwurf speicherte.
    pub history_id: String,
    /// Kurz davor, in Sekunden seit 1970.
    pub began_at: i64,
    /// Unterhaltung, in der der Entwurf zuletzt lag; `None`, solange Daylane sie nicht kennt.
    pub thread_id: Option<String>,
    /// Ob der Stand ankam, ist offen. Dann liegt der Entwurf vielleicht schon in einer anderen
    /// Unterhaltung.
    pub is_open: bool,
    /// Siehe [`crate::mail_header::content_key`].
    pub key: i64,
    /// IDs anderer Mails, die seitdem von hier hinausgingen; um diese geht es nicht.
    pub others: Vec<String>,
}

/// Worauf eine Mail antwortet. Message-IDs ohne spitze Klammern.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answers {
    pub in_reply_to: Option<String>,
    /// Die Mails der Unterhaltung, die älteste zuerst.
    pub references: Vec<String>,
}

// ---------- Kalender ----------

/// Ein Kalender des Kontos, etwa der Standardkalender oder „Geburtstage“.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Calendar {
    pub id: String,
    pub name: Option<String>,
    /// Farbname des Anbieters wie `lightBlue` oder `auto`.
    pub color: Option<String>,
    /// Vom Benutzer gewählte Farbe als `#rrggbb`; leer, wenn keine gewählt ist.
    pub hex_color: Option<String>,
    pub is_default: bool,
    pub can_edit: Option<bool>,
    /// Teams-Besprechungen lassen sich darin anlegen; `None`, solange unbekannt.
    pub teams_meetings: Option<bool>,
    pub owner: Option<Recipient>,
}

/// Ein Teilnehmer eines Termins samt seiner Antwort.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attendee {
    pub name: Option<String>,
    pub address: Option<String>,
    /// `required`, `optional` oder `resource`.
    pub kind: Option<String>,
    /// `none`, `organizer`, `tentativelyAccepted`, `accepted`, `declined` oder `notResponded`.
    pub response: Option<String>,
}

/// Ein Termin im abgeglichenen Zeitraum: einzeln, Vorkommen oder Ausnahme
/// einer Serie. Serien selbst löst der Anbieter auf; ihre Vorlage (series
/// master) wird nicht gespeichert.
///
/// Zeiten sind UTC im Format `YYYY-MM-DDTHH:MM:SSZ`. Bei ganztägigen Terminen
/// ist es Mitternacht des ersten Tags bzw. des Tags nach dem letzten.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    /// Kalender, in dem der Termin laut dem abgleichenden Bestand liegt.
    pub calendar_id: String,
    pub series_master_id: Option<String>,
    /// `singleInstance`, `occurrence` oder `exception`.
    pub event_type: Option<String>,
    pub subject: Option<String>,
    pub body_preview: Option<String>,
    pub body: Option<MessageBody>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub is_all_day: Option<bool>,
    pub location: Option<String>,
    pub organizer: Option<Recipient>,
    pub attendees: Option<Vec<Attendee>>,
    /// Eigene Antwort, Werte wie bei `Attendee::response`.
    pub response_status: Option<String>,
    pub response_requested: Option<bool>,
    pub is_organizer: Option<bool>,
    pub is_cancelled: Option<bool>,
    /// `free`, `tentative`, `busy`, `oof`, `workingElsewhere` oder `unknown`.
    pub show_as: Option<String>,
    /// `normal`, `personal`, `private` oder `confidential`.
    pub sensitivity: Option<String>,
    pub is_online_meeting: Option<bool>,
    pub join_url: Option<String>,
    pub categories: Option<Vec<String>>,
    pub is_reminder_on: Option<bool>,
    pub reminder_minutes: Option<i64>,
    pub has_attachments: Option<bool>,
}

/// Beschreibung eines Termins, wie sie gerade beim Anbieter steht.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventBody {
    pub is_online_meeting: bool,
    pub body: Option<MessageBody>,
}

/// Zeitraum, für den Termine abgeglichen werden: `[start, end)` in UTC im
/// Format `YYYY-MM-DDTHH:MM:SSZ`. Ein Delta-Link gilt nur für den Zeitraum,
/// mit dem der Abgleich begann.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeWindow {
    pub start: String,
    pub end: String,
}

/// Wie jemand in einer Zeit belegt ist; freie Zeiten kommen gar nicht vor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BusyStatus {
    Tentative,
    Busy,
    Oof,
    /// Der Anbieter nennt die Zeit, aber nicht, was sie bedeutet.
    Unknown,
}

/// Eine belegte Zeit `[start, end)` in UTC, ohne Titel und Ort.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BusyTime {
    pub start: String,
    pub end: String,
    pub status: BusyStatus,
}

/// Belegte Zeiten einer Adresse; `None`, wenn der Anbieter sie nicht zeigt,
/// etwa bei Leuten außerhalb der Organisation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub address: String,
    pub busy: Option<Vec<BusyTime>>,
}

impl TimeWindow {
    /// Kurzname für den Sync-Stand, z. B. `2026-09` für einen Zeitraum ab September.
    pub fn key(&self) -> &str {
        self.start.get(..7).unwrap_or(&self.start)
    }
}

// ---------- Termine schreiben ----------

/// Ortszeit samt Zeitzone, wie der Anbieter sie für neue oder geänderte
/// Termine bekommt. Nur so bleiben Serien bei der Zeitumstellung auf ihrer
/// Uhrzeit. `date_time` ist `YYYY-MM-DDTHH:MM:SS`, `time_zone` ein IANA-Name
/// wie `Europe/Berlin`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZonedTime {
    pub date_time: String,
    pub time_zone: String,
}

/// Abwesenheitsnotiz: die automatische Antwort des Postfachs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoReply {
    pub mode: AutoReplyMode,
    /// Beginn und Ende (`YYYY-MM-DDTHH:MM:SSZ`), nur bei `Scheduled`.
    pub start: Option<String>,
    pub end: Option<String>,
    /// HTML für Absender aus der eigenen Organisation.
    pub internal_message: String,
    /// HTML für alle anderen Absender.
    pub external_message: String,
    pub external_audience: AutoReplyAudience,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AutoReplyMode {
    Off,
    /// An, bis jemand sie ausschaltet.
    Always,
    /// An von `start` bis `end`; den Wechsel erledigt der Anbieter.
    Scheduled,
}

/// Welche Absender außerhalb der Organisation eine Antwort bekommen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AutoReplyAudience {
    None,
    Contacts,
    All,
}

/// Wiederholung eines neuen Termins, ausgehend von seinem Beginn: täglich,
/// wöchentlich an festen Wochentagen, monatlich am selben Tag, jährlich am
/// selben Datum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecurrenceKind {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recurrence {
    pub kind: RecurrenceKind,
    /// Jeder wievielte Tag, jede wievielte Woche usw.; mindestens 1.
    pub interval: u32,
    /// Wochentage einer wöchentlichen Serie, samt dem des Beginns; leer heißt
    /// nur dieser.
    #[serde(default)]
    pub weekdays: Vec<Weekday>,
    /// Letzter möglicher Tag `YYYY-MM-DD`.
    pub until: Option<String>,
    /// Anzahl der Termine, statt `until`; ohne beides endet die Serie nicht.
    #[serde(default)]
    pub count: Option<u32>,
}

/// Felder eines Termins beim Anlegen oder Ändern. `None` heißt beim Ändern
/// „unverändert“ und beim Anlegen „Vorgabe des Anbieters“.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventFields {
    pub subject: Option<String>,
    pub start: Option<ZonedTime>,
    pub end: Option<ZonedTime>,
    pub is_all_day: Option<bool>,
    /// Leer entfernt den Ort.
    pub location: Option<String>,
    pub body_html: Option<String>,
    /// Teilnehmende mit `kind` `required` oder `optional`; eine Änderung
    /// verschickt Einladungen bzw. Absagen.
    pub attendees: Option<Vec<Attendee>>,
    pub show_as: Option<String>,
    pub sensitivity: Option<String>,
    pub is_reminder_on: Option<bool>,
    pub reminder_minutes: Option<i64>,
    /// `true` macht den Termin zur Teams-Besprechung; zurück geht es bei
    /// Graph nicht.
    pub is_online_meeting: Option<bool>,
}

impl EventFields {
    pub fn is_empty(&self) -> bool {
        *self == EventFields::default()
    }

    /// Übernimmt die gesetzten Felder von `change`.
    pub fn merge(&mut self, change: &EventFields) {
        macro_rules! take {
            ($($field:ident),*) => {
                $(if change.$field.is_some() { self.$field = change.$field.clone(); })*
            };
        }
        take!(
            subject,
            start,
            end,
            is_all_day,
            location,
            body_html,
            attendees,
            show_as,
            sensitivity,
            is_reminder_on,
            reminder_minutes,
            is_online_meeting
        );
    }
}

/// Was eine Änderung an einem Serientermin betrifft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditScope {
    /// Nur dieser Termin bzw. dieses Vorkommen.
    Occurrence,
    /// Die ganze Serie.
    Series,
}

/// Neue Uhrzeit einer ganzen Serie: Beginn um `start_delta_minutes`
/// verschoben, Dauer `duration_minutes`. Das Datum der Serie bleibt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesTime {
    pub start_delta_minutes: i64,
    pub duration_minutes: i64,
    /// Zeitzone, in der die Uhrzeit gilt (IANA-Name der Oberfläche).
    pub time_zone: String,
}

/// Antwort auf eine Einladung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EventResponse {
    Accept,
    TentativelyAccept,
    Decline,
}

impl EventResponse {
    /// Aktion bei Graph (`/events/{id}/accept` usw.).
    pub fn action(self) -> &'static str {
        match self {
            EventResponse::Accept => "accept",
            EventResponse::TentativelyAccept => "tentativelyAccept",
            EventResponse::Decline => "decline",
        }
    }

    /// Eigener Antwortstatus danach, wie ihn der Anbieter nennt.
    pub fn status(self) -> &'static str {
        match self {
            EventResponse::Accept => "accepted",
            EventResponse::TentativelyAccept => "tentativelyAccepted",
            EventResponse::Decline => "declined",
        }
    }
}

/// Eine eigene Änderung an einem Termin, wie sie in der allgemeinen Outbox
/// (`pending_op`) wartet. Das Ziel (Termin, Vorkommen oder Serie) steht
/// neben der Änderung, nicht in ihr.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum EventOp {
    #[serde(rename_all = "camelCase")]
    Create {
        calendar_id: String,
        fields: EventFields,
        recurrence: Option<Recurrence>,
    },
    #[serde(rename_all = "camelCase")]
    Update {
        fields: EventFields,
        series_time: Option<SeriesTime>,
    },
    Delete,
    #[serde(rename_all = "camelCase")]
    Respond {
        response: EventResponse,
        comment: Option<String>,
        send_response: bool,
    },
}

impl EventOp {
    pub fn kind(&self) -> &'static str {
        match self {
            EventOp::Create { .. } => "create",
            EventOp::Update { .. } => "update",
            EventOp::Delete => "delete",
            EventOp::Respond { .. } => "respond",
        }
    }
}

// ---------- Mail-Aktionen ----------

/// Eine eigene Änderung an einer Mail, wie sie in der allgemeinen Outbox
/// (`pending_op`) wartet. Die Mail steht neben der Änderung, nicht in ihr.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum MailOp {
    /// Gelesen oder ungelesen.
    #[serde(rename_all = "camelCase")]
    SetRead { is_read: bool },
    /// Gekennzeichnet oder nicht.
    #[serde(rename_all = "camelCase")]
    SetFlag { flagged: bool },
    /// Kategorien ergänzen und entfernen; andere bleiben, wie sie beim Anbieter sind.
    Categorize {
        add: Vec<String>,
        remove: Vec<String>,
    },
    /// In einen anderen Ordner, auch nach „Archiv“ oder „Gelöschte Elemente“.
    #[serde(rename_all = "camelCase")]
    Move { destination_id: String },
    /// Eigene Labels geben und nehmen, vielleicht samt neuem Platz; nur bei Gmail.
    Label(LabelOp),
    /// Endgültig löschen; nur für Mails in „Gelöschte Elemente“.
    Delete,
}

/// Wann ein Label in der Ordnerleiste steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LabelVisibility {
    Show,
    /// Nur mit ungelesenen Mails.
    ShowIfUnread,
    Hide,
}

/// Farben eines Labels als `#rrggbb`. Gmail nimmt beide nur zusammen und nur aus seiner Palette.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelColor {
    pub text_color: String,
    pub background_color: String,
}

/// Name eines Labels und das Label, unter dem es liegt; `None` auf oberster Ebene. Auch ein `/`
/// im Namen gliedert.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelPlace {
    pub parent_id: Option<String>,
    pub name: String,
}

/// Ein Label, das jemand anlegen will.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewLabel {
    pub place: LabelPlace,
    pub color: Option<LabelColor>,
    pub sidebar: LabelVisibility,
    pub in_lists: bool,
}

/// Was sich an einem Label ändern soll. Alles andere bleibt, wie es beim Anbieter ist.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LabelEdit {
    pub place: Option<LabelPlace>,
    /// So hieß es, als jemand anfing, es umzubenennen. Blieben beim ersten Versuch Labels
    /// darunter zurück, findet der nächste sie daran.
    pub former_name: Option<String>,
    pub color: Option<LabelColor>,
    /// Nimmt ihm seine Farbe; `color` gilt dann nicht.
    pub removes_color: bool,
    pub sidebar: Option<LabelVisibility>,
    pub in_lists: Option<bool>,
}

/// Was mit einem Label verschwände.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelLoss {
    /// Mails, die es tragen; `None`, wenn der Anbieter es nicht sagt.
    pub mails: Option<usize>,
    /// IDs der Labels darunter.
    pub below: Vec<String>,
}

/// Eigene Labels, die eine Mail bekommt und verliert. Andere bleiben, wie sie beim Anbieter sind.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelOp {
    pub add: Vec<String>,
    pub remove: Vec<String>,
    /// Wohin die Mail dabei kommt, wie bei [`MailOp::Move`]; `None`: Sie bleibt, wo sie ist.
    pub destination_id: Option<String>,
    /// Gilt das Ziel nur, solange die Mail im Posteingang liegt? Legt sie inzwischen jemand in den
    /// Papierkorb oder nach Spam, bleibt sie dann dort.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub only_from_inbox: bool,
}

impl LabelOp {
    pub fn is_empty(&self) -> bool {
        self.add.is_empty() && self.remove.is_empty() && self.destination_id.is_none()
    }

    /// Beide Änderungen in einer; wo sie sich widersprechen, gilt `later`.
    #[must_use]
    pub fn followed_by(mut self, later: Self) -> Self {
        let is_settled = |id: &String| later.add.contains(id) || later.remove.contains(id);
        self.add.retain(|id| !is_settled(id));
        self.remove.retain(|id| !is_settled(id));
        self.add.extend(later.add);
        self.remove.extend(later.remove);
        if later.destination_id.is_some() {
            // Was vorher noch wartete, holte sie vielleicht erst aus dem Papierkorb.
            let was_moved = self.destination_id.is_some() && !self.only_from_inbox;
            self.only_from_inbox = later.only_from_inbox && !was_moved;
            self.destination_id = later.destination_id;
        }
        self
    }

    /// Dieselbe Änderung, ohne die Mail zu verschieben.
    #[must_use]
    pub fn in_place(self) -> Self {
        Self {
            destination_id: None,
            only_from_inbox: false,
            ..self
        }
    }

    /// Dieselbe Änderung ohne diese Labels.
    #[must_use]
    pub fn without(mut self, labels: &BTreeSet<String>) -> Self {
        self.add.retain(|id| !labels.contains(id));
        self.remove.retain(|id| !labels.contains(id));
        self
    }
}

impl MailOp {
    pub fn kind(&self) -> &'static str {
        match self {
            MailOp::SetRead { .. } => "read",
            MailOp::SetFlag { .. } => "flag",
            MailOp::Categorize { .. } => "categories",
            MailOp::Move { .. } => "move",
            MailOp::Label(_) => "label",
            MailOp::Delete => "delete",
        }
    }
}

/// Felder einer Mail, die eine Änderung setzt; `None` heißt unverändert.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MessageFlags {
    pub is_read: Option<bool>,
    pub flagged: Option<bool>,
    /// Ersetzt alle Kategorien.
    pub categories: Option<Vec<String>>,
}

/// Eine Änderung in der allgemeinen Outbox: an einem Termin, einer Mail
/// oder einem Kontakt.
// Änderungen leben nur kurz und einzeln; Boxen lohnt sich nicht.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingChange {
    Event(EventOp),
    Mail(MailOp),
    Contact(ContactOp),
}

impl PendingChange {
    /// Wert der Spalte `entity`.
    pub fn entity(&self) -> &'static str {
        match self {
            PendingChange::Event(_) => "event",
            PendingChange::Mail(_) => "mail",
            PendingChange::Contact(_) => "contact",
        }
    }

    /// Wert der Spalte `kind`.
    pub fn kind(&self) -> &'static str {
        match self {
            PendingChange::Event(op) => op.kind(),
            PendingChange::Mail(op) => op.kind(),
            PendingChange::Contact(op) => op.kind(),
        }
    }
}

impl From<EventOp> for PendingChange {
    fn from(op: EventOp) -> Self {
        PendingChange::Event(op)
    }
}

impl From<MailOp> for PendingChange {
    fn from(op: MailOp) -> Self {
        PendingChange::Mail(op)
    }
}

/// Eine Mail-Aktion, wie die Oberfläche sie auslöst.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum MailAction {
    MarkRead,
    MarkUnread,
    Flag,
    Unflag,
    /// In den Archivordner verschieben.
    Archive,
    /// Nach „Gelöschte Elemente“ verschieben; dort endgültig löschen.
    Delete,
    #[serde(rename_all = "camelCase")]
    Move {
        folder_id: String,
    },
    /// Eigene Labels geben und nehmen; nur bei Gmail. Mit `folder_id` zieht die Mail dabei um,
    /// etwa aus dem Posteingang ins Archiv, wenn jemand sie in ein Label verschiebt.
    #[serde(rename_all = "camelCase")]
    Label {
        add: Vec<String>,
        remove: Vec<String>,
        folder_id: Option<String>,
    },
}

/// Ein Kontaktordner, etwa der Standardordner „Kontakte“ oder ein eigener.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContactFolder {
    pub id: String,
    pub parent_id: Option<String>,
    pub display_name: Option<String>,
    pub is_default: bool,
}

/// Postanschrift eines Kontakts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostalAddress {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub street: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub postal_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country_or_region: Option<String>,
}

impl PostalAddress {
    /// Keine Angabe enthält Text.
    pub fn is_empty(&self) -> bool {
        [
            &self.street,
            &self.postal_code,
            &self.city,
            &self.state,
            &self.country_or_region,
        ]
        .iter()
        .all(|f| f.as_deref().is_none_or(|v| v.trim().is_empty()))
    }
}

/// Ein Kontakt.
///
/// Vom Anbieter gilt wie überall: `None` heißt „nicht geliefert“. Hat der
/// Anbieter ein Feld geleert, steht dort ein leerer Wert (`Some("")`, leere
/// Liste, leere Anschrift). Aus der Datenbank gelesen heißt `None` „kein Wert“.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contact {
    pub id: String,
    /// Ordner, in dem der Kontakt laut dem abgleichenden Bestand liegt.
    pub folder_id: String,
    pub display_name: Option<String>,
    pub given_name: Option<String>,
    pub middle_name: Option<String>,
    pub surname: Option<String>,
    pub nick_name: Option<String>,
    pub title: Option<String>,
    pub generation: Option<String>,
    pub file_as: Option<String>,
    pub email_addresses: Option<Vec<Recipient>>,
    pub im_addresses: Option<Vec<String>>,
    pub business_phones: Option<Vec<String>>,
    pub home_phones: Option<Vec<String>>,
    pub mobile_phone: Option<String>,
    pub company_name: Option<String>,
    pub department: Option<String>,
    pub job_title: Option<String>,
    pub office_location: Option<String>,
    pub profession: Option<String>,
    pub manager: Option<String>,
    pub assistant_name: Option<String>,
    pub spouse_name: Option<String>,
    pub business_home_page: Option<String>,
    pub business_address: Option<PostalAddress>,
    pub home_address: Option<PostalAddress>,
    pub other_address: Option<PostalAddress>,
    /// Geburtstag als `YYYY-MM-DD`.
    pub birthday: Option<String>,
    pub personal_notes: Option<String>,
    pub categories: Option<Vec<String>>,
    pub change_key: Option<String>,
    /// Letzte Änderung beim Anbieter, UTC.
    pub modified_at: Option<String>,
}

// ---------- Eigene Änderungen an Kontakten ----------

/// Felder eines Kontakts, die eine eigene Änderung setzt. `None` heißt
/// unverändert, ein leerer Wert (leere Zeichenkette, leere Liste, leere
/// Anschrift) heißt geleert. Was das Formular nicht kennt (Spitzname,
/// Kategorien usw.), bleibt beim Anbieter, wie es ist.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub given_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub middle_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surname: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_addresses: Option<Vec<Recipient>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub business_phones: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_phones: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mobile_phone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub company_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub department: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub business_home_page: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub business_address: Option<PostalAddress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_address: Option<PostalAddress>,
    /// `YYYY-MM-DD`; leer heißt: kein Geburtstag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birthday: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal_notes: Option<String>,
}

macro_rules! contact_fields {
    ($m:ident) => {
        $m!(
            display_name,
            given_name,
            middle_name,
            surname,
            title,
            email_addresses,
            business_phones,
            home_phones,
            mobile_phone,
            company_name,
            department,
            job_title,
            business_home_page,
            business_address,
            home_address,
            birthday,
            personal_notes
        )
    };
}

impl ContactFields {
    pub fn is_empty(&self) -> bool {
        *self == ContactFields::default()
    }

    /// Übernimmt die gesetzten Felder von `change`.
    pub fn merge(&mut self, change: &ContactFields) {
        macro_rules! take {
            ($($field:ident),*) => {
                $(if change.$field.is_some() { self.$field = change.$field.clone(); })*
            };
        }
        contact_fields!(take);
    }

    /// Der Kontakt `id` mit diesen Feldern, für einen Upsert in die lokale
    /// Datenbank: Nicht gesetzte Felder bleiben dort, wie sie sind.
    pub fn to_contact(&self, id: &str, folder_id: &str) -> Contact {
        let mut contact = Contact {
            id: id.to_owned(),
            folder_id: folder_id.to_owned(),
            ..Contact::default()
        };
        macro_rules! put {
            ($($field:ident),*) => {
                $(contact.$field = self.$field.clone();)*
            };
        }
        contact_fields!(put);
        contact
    }
}

/// Eine eigene Änderung an einem Kontakt, wie sie in der allgemeinen Outbox
/// (`pending_op`) wartet. Der Kontakt steht neben der Änderung, nicht in ihr.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum ContactOp {
    /// Neuer Kontakt im Ordner `folder_id`; ohne im Standardordner, auch
    /// wenn dessen ID noch nicht bekannt ist.
    #[serde(rename_all = "camelCase")]
    Create {
        folder_id: Option<String>,
        fields: ContactFields,
    },
    #[serde(rename_all = "camelCase")]
    Update { fields: ContactFields },
    /// Landet beim Anbieter in „Gelöschte Elemente“.
    Delete,
}

impl ContactOp {
    pub fn kind(&self) -> &'static str {
        match self {
            ContactOp::Create { .. } => "create",
            ContactOp::Update { .. } => "update",
            ContactOp::Delete => "delete",
        }
    }
}

impl From<ContactOp> for PendingChange {
    fn from(op: ContactOp) -> Self {
        PendingChange::Contact(op)
    }
}
