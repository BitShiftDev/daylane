//! Benachrichtigungen: was gemeldet wird und wohin ein Klick darauf führt.
//!
//! Regeln (aus dem Projektplan):
//! - Neue Mails entscheidet der Kern: nur neu eingefügte, ungelesene Mails im
//!   Posteingang, nie beim ersten Abgleich oder einem Neuabgleich, nur ohne
//!   Fensterfokus, ab vier Mails als Sammelmeldung.
//! - Erinnerungen: Ein Takt alle 30 s prüft `start - reminder_minutes`.
//!   Gemeldete stehen in `reminder_notified`, verpasste der letzten 15 Minuten
//!   werden nachgeholt.
//!
//! Dieses Modul baut nur die Meldungen; angezeigt werden sie über
//! `desktop::Notifier` (Linux: `org.freedesktop.Notifications`).

pub mod desktop;
pub mod reminders;

use serde::Serialize;

use crate::model::Message;
use crate::texts;

/// Wohin ein Klick auf eine Meldung führt, und in welchem Konto; geht als
/// Ereignis an die Oberfläche.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Target {
    /// Eine Mail im Lesebereich.
    #[serde(rename_all = "camelCase")]
    Message {
        account_id: String,
        folder_id: String,
        message_id: String,
        conversation_id: Option<String>,
    },
    /// Ein Ordner, etwa der Posteingang nach einer Sammelmeldung.
    #[serde(rename_all = "camelCase")]
    Folder {
        account_id: String,
        folder_id: String,
    },
    /// Ein Termin; `start` (UTC, bei ganztägigen Mitternacht des Tags in UTC)
    /// führt die Ansicht zum richtigen Tag.
    #[serde(rename_all = "camelCase")]
    Event {
        account_id: String,
        event_id: String,
        start: String,
        all_day: bool,
    },
}

/// Art der Meldung, für das Hinweisfeld `category` und die Dringlichkeit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Mail,
    Reminder,
}

/// Eine Meldung, fertig zum Anzeigen. Texte sind schlichter Text; das
/// Maskieren für Server mit Markup übernimmt die Anzeige.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub kind: Kind,
    pub title: String,
    pub body: String,
    pub target: Target,
}

impl Note {
    /// Nennt das Konto im Titel; `None`, wenn es nur eins gibt.
    pub fn for_account(mut self, name: Option<&str>) -> Self {
        if let Some(name) = name {
            self.title = format!("{} · {name}", self.title);
        }
        self
    }
}

/// Ab so vielen neuen Mails auf einmal gibt es eine Sammelmeldung.
pub const SUMMARY_FROM: usize = 4;

/// So viele Zeichen der Vorschau stehen in der Meldung einer Mail.
const PREVIEW_CHARS: usize = 140;

/// Meldungen für neue Mails eines Ordners, `mails` neueste zuerst: bis drei
/// je eine, ab vier eine Sammelmeldung, die den Ordner öffnet.
pub fn new_mail_notes(account_id: &str, folder_id: &str, mails: &[Message]) -> Vec<Note> {
    if mails.len() >= SUMMARY_FROM {
        return vec![Note {
            kind: Kind::Mail,
            title: texts::notify::new_messages(mails.len()),
            body: summary_body(mails),
            target: Target::Folder {
                account_id: account_id.to_owned(),
                folder_id: folder_id.to_owned(),
            },
        }];
    }
    mails
        .iter()
        .map(|m| Note {
            kind: Kind::Mail,
            title: sender(m),
            body: mail_body(m),
            target: Target::Message {
                account_id: account_id.to_owned(),
                folder_id: folder_id.to_owned(),
                message_id: m.id.clone(),
                conversation_id: m.conversation_id.clone(),
            },
        })
        .collect()
}

fn sender(m: &Message) -> String {
    m.from
        .as_ref()
        .and_then(|f| non_empty(f.name.as_deref()).or(non_empty(f.address.as_deref())))
        .unwrap_or_else(|| texts::notify::unknown_sender())
        .to_owned()
}

fn mail_body(m: &Message) -> String {
    let subject = non_empty(m.subject.as_deref()).unwrap_or_else(|| texts::notify::no_subject());
    match non_empty(m.body_preview.as_deref()) {
        Some(preview) => format!("{subject}\n{}", shorten(preview, PREVIEW_CHARS)),
        None => subject.to_owned(),
    }
}

/// „Von Anna, Ben, Carla und 2 weiteren“: Absender ohne Wiederholung.
fn summary_body(mails: &[Message]) -> String {
    let mut names: Vec<String> = Vec::new();
    for m in mails {
        let name = sender(m);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    const SHOWN: usize = 3;
    let more = names.len().saturating_sub(SHOWN);
    names.truncate(SHOWN);
    texts::notify::from_senders(&names, more)
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|v| !v.is_empty())
}

/// Kürzt auf höchstens `max` Zeichen samt „…“, mit Leerraum zu einem Leerzeichen gefaltet.
fn shorten(text: &str, max: usize) -> String {
    let folded = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if folded.chars().count() <= max {
        return folded;
    }
    let mut cut: String = folded.chars().take(max - 1).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    cut
}

/// Maskiert Text für Benachrichtigungsserver, die im Text Markup erlauben.
/// Inhalte aus Mails sind fremd und dürfen keine Formatierung oder Links bilden.
pub fn escape_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Recipient;
    use crate::texts::tests_support::{in_english, in_english_of};

    fn mail(id: &str, name: Option<&str>, subject: Option<&str>) -> Message {
        Message {
            id: id.into(),
            folder_id: "inbox".into(),
            conversation_id: Some(format!("conv-{id}")),
            subject: subject.map(Into::into),
            from: Some(Recipient {
                name: name.map(Into::into),
                address: Some(format!("{id}@example.org")),
            }),
            body_preview: Some("Hallo,\n\n  anbei   die Zahlen.".into()),
            is_read: Some(false),
            ..Message::default()
        }
    }

    #[test]
    fn up_to_three_mails_get_one_note_each() {
        let mails = [
            mail("m1", Some("Anna Berg"), Some("Zahlen")),
            mail("m2", None, Some("   ")),
            mail("m3", Some(""), None),
        ];
        let notes = new_mail_notes("user-1", "inbox", &mails);
        assert_eq!(notes.len(), 3);
        assert_eq!(notes[0].title, "Anna Berg");
        assert_eq!(notes[0].body, "Zahlen\nHallo, anbei die Zahlen.");
        assert_eq!(
            notes[0].target,
            Target::Message {
                account_id: "user-1".into(),
                folder_id: "inbox".into(),
                message_id: "m1".into(),
                conversation_id: Some("conv-m1".into()),
            }
        );
        // Ohne Namen steht die Adresse da, ohne Betreff ein Platzhalter.
        assert_eq!(notes[1].title, "m2@example.org");
        assert!(notes[1].body.starts_with("(Kein Betreff)\n"));
        assert_eq!(notes[2].title, "m3@example.org");
        assert_eq!(notes[2].kind, Kind::Mail);
    }

    #[test]
    fn four_mails_make_a_summary_for_the_folder() {
        let mails = [
            mail("m1", Some("Anna"), None),
            mail("m2", Some("Ben"), None),
            mail("m3", Some("Anna"), None),
            mail("m4", Some("Carla"), None),
        ];
        let notes = new_mail_notes("user-1", "inbox", &mails);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].title, "4 neue Mails");
        assert_eq!(notes[0].body, "Von Anna, Ben, Carla");
        assert_eq!(
            notes[0].target,
            Target::Folder {
                account_id: "user-1".into(),
                folder_id: "inbox".into()
            }
        );

        let mut many: Vec<Message> = ["A", "B", "C", "D", "E"]
            .iter()
            .enumerate()
            .map(|(i, n)| mail(&format!("x{i}"), Some(n), None))
            .collect();
        assert_eq!(
            new_mail_notes("user-1", "inbox", &many)[0].body,
            "Von A, B, C und 2 weiteren"
        );
        many.pop();
        assert_eq!(
            new_mail_notes("user-1", "inbox", &many)[0].body,
            "Von A, B, C und einem weiteren Absender"
        );
    }

    #[test]
    fn notes_speak_english() {
        let _english = in_english();
        let mut unknown = mail("m1", None, Some(" "));
        unknown.from = None;
        let note = new_mail_notes("user-1", "inbox", &[unknown]).remove(0);
        assert_eq!(note.title, "Unknown sender");
        assert!(note.body.starts_with("(no subject)\n"), "{}", note.body);

        let summary = |names: &[&str]| {
            let mails: Vec<Message> = names
                .iter()
                .enumerate()
                .map(|(i, n)| mail(&format!("m{i}"), Some(n), None))
                .collect();
            new_mail_notes("user-1", "inbox", &mails).remove(0)
        };
        assert_eq!(summary(&["A", "A", "A", "A"]).title, "4 new messages");
        assert_eq!(summary(&["A", "A", "A", "A"]).body, "From A");
        assert_eq!(summary(&["A", "B", "A", "A"]).body, "From A and B");
        assert_eq!(summary(&["A", "B", "C", "A"]).body, "From A, B and C");
        assert_eq!(
            summary(&["A", "B", "C", "D"]).body,
            "From A, B, C and 1 other"
        );
        assert_eq!(
            summary(&["A", "B", "C", "D", "E"]).body,
            "From A, B, C and 2 others"
        );
        let _american = in_english_of("US");
        assert_eq!(
            summary(&["A", "B", "C", "D"]).body,
            "From A, B, C, and 1 other"
        );
    }

    #[test]
    fn the_button_speaks_the_language_of_the_app() {
        assert_eq!(texts::notify::open(), "Öffnen");
        let _english = in_english();
        assert_eq!(texts::notify::open(), "Open");
    }

    #[test]
    fn account_is_named_only_when_there_are_several() {
        let note = new_mail_notes("user-1", "inbox", &[mail("m1", Some("Anna"), None)]).remove(0);
        assert_eq!(note.clone().for_account(None), note);
        let named = note.for_account(Some("alex@example.org"));
        assert_eq!(named.title, "Anna · alex@example.org");
    }

    #[test]
    fn no_mails_no_notes() {
        assert!(new_mail_notes("user-1", "inbox", &[]).is_empty());
    }

    #[test]
    fn long_previews_are_shortened() {
        let text = "Wort ".repeat(100);
        let short = shorten(&text, 20);
        assert_eq!(short.chars().count(), 20);
        assert!(short.ends_with("Wort…") || short.ends_with('…'));
        assert_eq!(shorten("kurz", 20), "kurz");
    }

    #[test]
    fn markup_is_escaped() {
        assert_eq!(
            escape_markup(r#"<a href="x">Tom & 'Jerry'</a>"#),
            "&lt;a href=&quot;x&quot;&gt;Tom &amp; &apos;Jerry&apos;&lt;/a&gt;"
        );
    }

    #[test]
    fn targets_serialize_for_the_interface() {
        let target = Target::Event {
            account_id: "user-1".into(),
            event_id: "e1".into(),
            start: "2026-12-17T09:00:00Z".into(),
            all_day: false,
        };
        assert_eq!(
            serde_json::to_value(&target).unwrap(),
            serde_json::json!({"kind": "event", "accountId": "user-1", "eventId": "e1", "start": "2026-12-17T09:00:00Z", "allDay": false})
        );
        let target = Target::Message {
            account_id: "user-1".into(),
            folder_id: "f".into(),
            message_id: "m".into(),
            conversation_id: None,
        };
        assert_eq!(
            serde_json::to_value(&target).unwrap(),
            serde_json::json!({"kind": "message", "accountId": "user-1", "folderId": "f", "messageId": "m", "conversationId": null})
        );
    }
}
