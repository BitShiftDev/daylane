//! Kopfzeilen von Mails, wie sie IMAP und Gmail liefern: aus ihnen entsteht der Eintrag in
//! der Liste.
//!
//! Ein IMAP-Server könnte sie auch fertig zerlegt liefern (`ENVELOPE`). Dabei weichen
//! Server aber voneinander ab, und die Umlaute blieben trotzdem zu entschlüsseln.

use mail_parser::{AddressList, DateTime, MessageParser};
use sha2::{Digest, Sha256};

use crate::model::{Answers, BodyType, Message, MessageBody, Recipient};
use crate::text::{collapse_whitespace, html_to_text};

/// Kopfzeilen, die Daylane über IMAP für die Liste holt.
pub(crate) const FIELDS: &str = "DATE FROM SENDER TO CC SUBJECT MESSAGE-ID IN-REPLY-TO \
     REFERENCES IMPORTANCE X-PRIORITY CONTENT-TYPE";

/// Kopfzeilen, die [`conversation`] braucht.
pub(crate) const CONVERSATION_FIELDS: &str = "MESSAGE-ID IN-REPLY-TO REFERENCES";

/// So viele Verweise zählen höchstens, die ältesten und die neuesten. Manche
/// Mailinglisten nennen Hunderte.
const MAX_REFERENCES: usize = 100;

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Header {
    /// Mit spitzen Klammern, wie im Datenmodell.
    message_id: Option<String>,
    pub subject: String,
    from: Option<Recipient>,
    pub to: Vec<Recipient>,
    pub cc: Vec<Recipient>,
    /// Nur, wenn die ganze Mail da ist; in [`FIELDS`] steht `BCC` nicht.
    pub bcc: Vec<Recipient>,
    sent_at: Option<String>,
    importance: &'static str,
    /// Eigene Message-ID und alle, auf die sich die Mail bezieht, die älteste zuerst.
    pub references: Vec<i64>,
    /// Laut `Content-Type` besteht die Mail aus mehreren Dateien; nur, wenn ihr Aufbau fehlt.
    pub is_mixed: bool,
}

impl Header {
    pub fn read(raw: &[u8]) -> Self {
        // Kopfzeilen ohne Kodierung sind heute UTF-8 und waren früher Windows-1252.
        let text = match std::str::from_utf8(raw) {
            Ok(_) => raw.into(),
            Err(_) => mail_parser::Charset::Windows1252
                .decode(raw)
                .into_owned()
                .into_bytes()
                .into(),
        };
        let text: std::borrow::Cow<'_, [u8]> = text;
        let Some(message) = MessageParser::new().parse_headers(&text) else {
            return Self {
                importance: "normal",
                ..Self::default()
            };
        };
        let own = message
            .message_id()
            .map(str::trim)
            .filter(|id| !id.is_empty());
        let mut ids: Vec<&str> = Vec::new();
        ids.extend(message.references().iter().flat_map(|list| list.iter()));
        ids.extend(message.in_reply_to().iter().flat_map(|list| list.iter()));
        ids.extend(own);
        let mut references: Vec<i64> = Vec::new();
        for id in ids.into_iter().map(str::trim).filter(|id| !id.is_empty()) {
            let reference = checksum(&[id]);
            if !references.contains(&reference) {
                references.push(reference);
            }
        }
        if references.len() > MAX_REFERENCES {
            // Die eigene steht am Ende und bleibt damit.
            references.drain(MAX_REFERENCES / 2..references.len() - MAX_REFERENCES / 2);
        }
        let field = |name: &'static str| {
            let value = message.headers().value(name)?;
            Some(value.as_text()?.trim().to_ascii_lowercase())
        };
        Self {
            message_id: own.map(|id| format!("<{id}>")),
            subject: message.subject().unwrap_or_default().trim().to_owned(),
            from: message
                .from()
                .and_then(|list| recipients(&list).into_iter().next())
                .or_else(|| recipients(&message.sender()?).into_iter().next()),
            to: message
                .all_to()
                .flat_map(|list| recipients(&list))
                .collect(),
            cc: message
                .all_cc()
                .flat_map(|list| recipients(&list))
                .collect(),
            bcc: message
                .all_bcc()
                .flat_map(|list| recipients(&list))
                .collect(),
            sent_at: message.date().and_then(utc),
            importance: importance(field("Importance"), field("X-Priority")),
            references,
            is_mixed: message
                .content_type()
                .is_some_and(|t| t.subtype().is_some_and(|s| s.eq_ignore_ascii_case("mixed"))),
        }
    }

    /// Woran die Mail wiederzuerkennen ist, wenn ihre Nummer nicht mehr gilt.
    pub fn match_key(&self) -> i64 {
        match &self.message_id {
            Some(id) => match_key(id),
            None => {
                let from = self.from.as_ref().and_then(|f| f.address.as_deref());
                checksum(&[
                    self.sent_at.as_deref().unwrap_or_default(),
                    from.unwrap_or_default(),
                    &self.subject,
                ])
            }
        }
    }

    /// Übernimmt die Angaben in eine Mail. Ohne Zeit des Eingangs gilt die des Absenders.
    pub fn fill(self, message: &mut Message) {
        message.internet_message_id = self.message_id;
        message.subject = Some(self.subject);
        message.from = self.from;
        message.to_recipients = Some(self.to);
        message.cc_recipients = Some(self.cc);
        message.received_at = message.received_at.take().or_else(|| self.sent_at.clone());
        message.sent_at = self.sent_at;
        message.importance = Some(self.importance.to_owned());
    }
}

/// Woran die Mail mit dieser Message-ID (mit spitzen Klammern) wiederzuerkennen ist.
pub(crate) fn match_key(message_id: &str) -> i64 {
    checksum(&[message_id])
}

/// Woran ein eigener Entwurf bei Gmail wiederzuerkennen ist: Datum, Betreff und Empfänger. Ob
/// Gmail die Message-ID behält, ist nicht sicher, und bliebe sie, trüge sie auch, was jemand
/// danach im Browser schrieb.
pub(crate) fn draft_key(message: &Message) -> i64 {
    let [subject, to, cc] = addressed(message);
    let sent_at = message.sent_at.as_deref().unwrap_or_default();
    checksum(&[sent_at, &subject, &to, &cc])
}

/// Woran eine gesendete Mail wiederzuerkennen ist: Betreff, Empfänger samt Blindkopien, die Wörter
/// ihres Textes und die Anhänge (`files`, Name und Größe). Ob Gmail beim Senden das Datum behält,
/// ist nicht sicher, und ohne den Text gleichen sich zwei Antworten an dieselben.
pub(crate) fn content_key(header: &Header, body: &MessageBody, files: &[(String, usize)]) -> i64 {
    let subject = collapse_whitespace(&header.subject);
    let [to, cc, bcc] = [&header.to, &header.cc, &header.bcc].map(|list| addresses(list));
    let text = match body.content_type {
        BodyType::Html => html_to_text(&body.content),
        BodyType::Text => body.content.clone(),
    };
    let text: String = text.chars().filter(|c| c.is_alphanumeric()).collect();
    let files = files.iter().map(|(name, size)| format!("{size} {name}"));
    let files = files.collect::<Vec<_>>().join("\n");
    checksum(&[&subject, &to, &cc, &bcc, &text, &files])
}

/// Betreff, Empfänger und Kopien, wie sie sich vergleichen lassen.
fn addressed(message: &Message) -> [String; 3] {
    let recipients = [&message.to_recipients, &message.cc_recipients];
    let recipients = recipients.map(|list| addresses(list.as_deref().unwrap_or_default()));
    let subject = collapse_whitespace(message.subject.as_deref().unwrap_or_default());
    let [to, cc] = recipients;
    [subject, to, cc]
}

fn addresses(list: &[Recipient]) -> String {
    let addresses = list.iter().filter_map(|r| r.address.as_deref());
    let addresses: Vec<String> = addresses.map(str::to_lowercase).collect();
    addresses.join(",")
}

/// Message-ID einer Mail und worauf sie sich bezieht, die älteste zuerst, ohne spitze Klammern.
pub(crate) fn conversation(raw: &[u8]) -> (Option<String>, Vec<String>) {
    let Some(message) = MessageParser::new().parse_headers(raw) else {
        return Default::default();
    };
    let own = message.message_id().map(|id| id.trim().to_owned());
    let mut references: Vec<String> = Vec::new();
    let earlier = message.references();
    let answered = message.in_reply_to();
    // Wie in RFC 5322: Ohne Verweise zählt, was die Mail beantwortet.
    for list in earlier.iter().chain(&answered) {
        for id in list.iter().map(str::trim) {
            if !id.is_empty() && !references.iter().any(|known| known == id) {
                references.push(id.to_owned());
            }
        }
    }
    (own.filter(|id| !id.is_empty()), references)
}

/// Welche Mail diese beantwortet und die Mails der Unterhaltung davor.
pub(crate) fn answers(raw: &[u8]) -> Answers {
    let answered = MessageParser::new().parse_headers(raw).and_then(|message| {
        let list = message.in_reply_to()?;
        let mut ids = list.iter().map(str::trim);
        ids.find(|id| !id.is_empty()).map(str::to_owned)
    });
    Answers {
        in_reply_to: answered,
        references: conversation(raw).1,
    }
}

/// Die ersten 64 Bit von SHA-256; genug, damit sich keine zwei Mails zufällig gleichen.
fn checksum(parts: &[&str]) -> i64 {
    let digest = Sha256::digest(parts.join("\n").as_bytes());
    let (first, _) = digest
        .split_first_chunk::<8>()
        .expect("SHA-256 hat 32 Bytes");
    i64::from_be_bytes(*first)
}

fn recipients(list: &AddressList<'_>) -> Vec<Recipient> {
    let text = |value: Option<&str>| {
        let value = value?.trim();
        (!value.is_empty()).then(|| value.to_owned())
    };
    list.mailboxes()
        .map(|mailbox| Recipient {
            name: text(mailbox.name()),
            address: text(mailbox.address()),
        })
        .filter(|r| r.name.is_some() || r.address.is_some())
        .collect()
}

fn importance(importance: Option<String>, priority: Option<String>) -> &'static str {
    match importance.as_deref() {
        Some("high") => "high",
        Some("low") => "low",
        Some(_) => "normal",
        // „1 (Highest)“ bis „5 (Lowest)“
        None => match priority.as_deref().and_then(|p| p.chars().next()) {
            Some('1' | '2') => "high",
            Some('4' | '5') => "low",
            _ => "normal",
        },
    }
}

fn utc(date: DateTime) -> Option<String> {
    date.is_valid()
        .then(|| DateTime::from_timestamp(date.to_timestamp()).to_rfc3339())
}

/// Liest die Zeit des Eingangs, etwa ` 5-Dec-2026 10:00:00 +0100`.
pub(crate) fn internal_date(value: &str) -> Option<String> {
    let (day, time) = value.trim().split_once(' ')?;
    let date = format!("{} {time}", day.replace('-', " "));
    utc(DateTime::parse_rfc822(&date)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(raw: &[u8]) -> (Header, Message) {
        let mut message = Message::default();
        Header::read(raw).fill(&mut message);
        (Header::read(raw), message)
    }

    #[test]
    fn reads_what_the_list_shows() {
        let (header, message) = read(
            "Subject: =?utf-8?q?Gr=C3=BC=C3=9Fe?=\r\n aus Bonn\r\n\
             From: =?iso-8859-1?q?J=FCrgen?= <juergen@example.org>\r\n\
             To: Team: a@example.org, \"Berg, Anna\" <anna@example.org>;\r\nCc: undisclosed:;\r\n\
             Date: Fri, 25 Dec 2026 10:00:00 +0100\r\nMessage-ID: <3@x>\r\n\
             References: <1@x> <2@x>\r\nIn-Reply-To: <2@x>\r\nX-Priority: 1 (Highest)\r\n\r\n"
                .as_bytes(),
        );
        assert_eq!(message.subject.as_deref(), Some("Grüße aus Bonn"));
        let recipient = |name: Option<&str>, address: &str| Recipient {
            name: name.map(str::to_owned),
            address: Some(address.to_owned()),
        };
        assert_eq!(
            message.from,
            Some(recipient(Some("Jürgen"), "juergen@example.org"))
        );
        assert_eq!(
            message.to_recipients,
            Some(vec![
                recipient(None, "a@example.org"),
                recipient(Some("Berg, Anna"), "anna@example.org")
            ])
        );
        assert_eq!(message.cc_recipients, Some(vec![]));
        assert_eq!(message.sent_at.as_deref(), Some("2026-12-25T09:00:00Z"));
        assert_eq!(message.internet_message_id.as_deref(), Some("<3@x>"));
        assert_eq!(message.importance.as_deref(), Some("high"));
        assert_eq!(
            header.references,
            [checksum(&["1@x"]), checksum(&["2@x"]), checksum(&["3@x"])]
        );
    }

    #[test]
    fn copes_with_raw_umlauts_and_missing_fields() {
        let (header, message) = read(b"Subject: Gr\xfc\xdfe\r\n\r\n");
        assert_eq!(message.subject.as_deref(), Some("Grüße"));
        assert!(header.references.is_empty());
        let other = Header::read(b"Subject: Anderes\r\n\r\n");
        assert_ne!(header.match_key(), other.match_key());

        let (_, message) = read(b"");
        assert_eq!(message.subject.as_deref(), Some(""));
        assert_eq!(message.importance.as_deref(), Some("normal"));
    }

    #[test]
    fn counts_only_the_first_and_last_of_many_references() {
        let many: String = (0..500).map(|n| format!("<{n}@x> ")).collect();
        let header =
            Header::read(format!("References: {many}\r\nMessage-ID: <e@x>\r\n\r\n").as_bytes());
        assert_eq!(header.references.len(), MAX_REFERENCES);
        assert_eq!(header.references[0], checksum(&["0@x"]));
        assert_eq!(header.references.last(), Some(&checksum(&["e@x"])));
    }

    #[test]
    fn an_own_draft_is_known_by_its_header() {
        let key = |raw: &str| draft_key(&read(raw.as_bytes()).1);
        let own = "Date: Fri, 25 Dec 2026 09:00:00 +0000\r\nSubject: Probe am\r\n Montag\r\n\
            To: Bernd <Bernd@example.org>\r\nCc: doris@example.org\r\nMessage-ID: <1@x>\r\n\r\n";
        // Gmail ordnet die Kopfzeilen vielleicht neu und ersetzt die Message-ID.
        let at_gmail = "To: bernd@example.org\r\nCc: <doris@example.org>\r\n\
            Subject: Probe am   Montag\r\nMessage-ID: <2@y>\r\n\
            Date: Fri, 25 Dec 2026 10:00:00 +0100\r\n\r\n";
        assert_eq!(key(own), key(at_gmail));
        for (from, to) in [("09:00:00", "09:00:01"), ("Probe", "Chor"), ("Cc", "Bcc")] {
            assert_ne!(key(own), key(&own.replace(from, to)));
        }
        // Gesendet zählt das Datum nicht, dafür der Text.
        let key = |raw: &str, content_type, content: &str| {
            let body = MessageBody {
                content_type,
                content: content.into(),
            };
            content_key(&Header::read(raw.as_bytes()), &body, &[])
        };
        let key_of_own = key(own, BodyType::Html, "<p>Bis\r\n Montag,</p><p>Jana</p>");
        let at_gmail = at_gmail.replace("10:00:00", "17:30:00");
        let html = "<div dir=\"ltr\">Bis&nbsp;Montag,<br>Jana</div>";
        assert_eq!(key(&at_gmail, BodyType::Html, html), key_of_own);
        let text = "Bis Montag,\n\nJana\n";
        assert_eq!(key(&at_gmail, BodyType::Text, text), key_of_own);
        for (from, to) in [("Probe", "Chor"), ("Cc", "Bcc"), ("bernd", "anna")] {
            let other = at_gmail.replace(from, to);
            assert_ne!(key(&other, BodyType::Html, html), key_of_own);
        }
        let other = html.replace("Montag", "Dienstag");
        assert_ne!(key(&at_gmail, BodyType::Html, &other), key_of_own);
        let blind = format!("Bcc: chefin@example.org\r\n{at_gmail}");
        assert_ne!(key(&blind, BodyType::Html, html), key_of_own);
        let with = |files: &[(&str, usize)]| {
            let files: Vec<_> = files.iter().map(|(name, n)| ((*name).into(), *n)).collect();
            let body = MessageBody {
                content_type: BodyType::Text,
                content: String::new(),
            };
            content_key(&Header::default(), &body, &files)
        };
        let keys = [
            with(&[]),
            with(&[("Plan.pdf", 7)]),
            with(&[("Plan.pdf", 8)]),
            with(&[("Chor.pdf", 7)]),
        ];
        assert_eq!(
            keys.iter().collect::<std::collections::HashSet<_>>().len(),
            4
        );
    }

    #[test]
    fn names_the_conversation_for_an_answer() {
        let raw =
            "Message-ID: <3@x>\r\nReferences: <1@x>\r\n <2@x> <1@x>\r\nIn-Reply-To: <2@x>\r\n\r\n";
        let (own, references) = conversation(raw.as_bytes());
        assert_eq!(own.as_deref(), Some("3@x"));
        assert_eq!(references, ["1@x", "2@x"]);
        let (own, references) = conversation(b"In-Reply-To: <2@x>\r\n\r\n");
        assert_eq!((own, references), (None, vec!["2@x".to_owned()]));
        assert_eq!(conversation(b""), (None, Vec::new()));
    }

    #[test]
    fn reads_the_time_of_arrival() {
        for (value, expected) in [
            (" 5-Dec-2026 10:00:00 +0100", Some("2026-12-05T09:00:00Z")),
            ("25-Dec-2026 00:30:00 +0100", Some("2026-12-24T23:30:00Z")),
            ("gestern", None),
        ] {
            assert_eq!(internal_date(value).as_deref(), expected);
        }
    }
}
