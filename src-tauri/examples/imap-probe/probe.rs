//! Die einzelnen Prüfungen und der Bericht darüber.
//!
//! **Nur lesen:** Den Posteingang öffnet `EXAMINE` statt `SELECT`, Mails holt
//! `BODY.PEEK`. Damit kann der Server selbst nichts als gelesen markieren. Zum Schluss
//! vergleicht das Programm die Markierungen mit denen vom Anfang.
//!
//! **Nichts Persönliches:** Im Bericht stehen Zahlen, Fähigkeiten und Namen von
//! Standardordnern wie „Gesendet“, aber keine Adressen, Betreffe, Texte oder Namen
//! eigener Ordner. Antworten, die Daylane nicht lesen kann, erscheinen ohne ihren Inhalt.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::time::Instant;

use daylane_lib::imap::proto::{
    AttributeValue, BodyStructure, MailboxDatum, NameAttribute, Response, ResponseCode,
    StatusAttribute,
};
use daylane_lib::imap::{Command, Connection, Connector, ImapError, Reply, Server, SignIn};

/// So viele der neuesten Mails sieht sich das Programm genauer an …
const MAILS: u32 = 500;
/// … in Abschnitten dieser Größe,
const PAGE: u32 = 100;
/// und von so vielen holt es den Anfang des Textes.
const TEXTS: usize = 10;
/// So viele Mails vergleicht der Test für Server ohne CONDSTORE.
const FLAGS: u32 = 20_000;
/// So viele unlesbare Antworten zeigt der Bericht.
const SHOWN: usize = 5;

/// Erweiterungen, die Daylane nutzen will, und wozu.
const WANTED: &[(&str, &str)] = &[
    ("CONDSTORE", "geänderte Markierungen finden"),
    ("QRESYNC", "gelöschte Mails finden"),
    ("MOVE", "in einem Schritt verschieben"),
    (
        "UIDPLUS",
        "neue Nummer nach dem Verschieben, einzeln löschen",
    ),
    ("SPECIAL-USE", "Rollen der Ordner"),
    ("LIST-STATUS", "Stand aller Ordner auf einmal"),
];

/// Übliche Namen der Standardordner, so geschrieben wie bei IMAP (`&APY-` ist „ö“).
const ROLES: &[(&str, NameAttribute<'static>, &[&str])] = &[
    (
        "Entwürfe",
        NameAttribute::Drafts,
        &["drafts", "draft", "entw&apw-rfe"],
    ),
    (
        "Gesendet",
        NameAttribute::Sent,
        &[
            "sent",
            "sent items",
            "sent messages",
            "gesendet",
            "gesendete objekte",
            "gesendete elemente",
        ],
    ),
    (
        "Papierkorb",
        NameAttribute::Trash,
        &[
            "trash",
            "deleted items",
            "deleted messages",
            "papierkorb",
            "gel&apy-scht",
            "gel&apy-schte objekte",
            "gel&apy-schte elemente",
        ],
    ),
    (
        "Spam",
        NameAttribute::Junk,
        &[
            "spam",
            "junk",
            "junk e-mail",
            "junk-e-mail",
            "spamverdacht",
            "unerw&apw-nscht",
        ],
    ),
    (
        "Archiv",
        NameAttribute::Archive,
        &["archive", "archives", "archiv"],
    ),
    ("Alle Nachrichten", NameAttribute::All, &[]),
];

pub struct Account {
    pub connector: Connector,
    pub server: Server,
    pub user: String,
    pub password: String,
}

/// Führt alle Prüfungen aus. Scheitert eine, steht das im Bericht und die nächste
/// folgt; nur ohne Anmeldung gibt es keinen Bericht.
pub async fn run(account: Account) -> Result<String, ImapError> {
    let start = Instant::now();
    let connection = account.sign_in().await?;
    let mut probe = Probe {
        report: format!("IMAP-Prüfung von Daylane für {}\n", account.server.host()),
        account,
        connection,
        lost: 0,
        unreadable: Vec::new(),
    };
    probe.connection(start).await;
    probe.capabilities();
    probe.folders().await;
    match probe.inbox().await {
        Ok(inbox) => {
            let before = probe.mails(&inbox).await;
            probe.changes(&inbox).await;
            probe.search().await;
            probe.unchanged(&before).await;
        }
        Err(e) => probe.failed("Öffnen", &e),
    }
    probe.deviations();
    probe.connection.sign_out().await;
    Ok(probe.report)
}

impl Account {
    async fn sign_in(&self) -> Result<Connection, ImapError> {
        self.connector
            .sign_in(&self.server, &self.user, &self.password)
            .await
    }
}

struct Probe {
    account: Account,
    connection: Connection,
    report: String,
    /// So oft ging die Verbindung verloren.
    lost: u32,
    /// Antworten, die Daylane nicht lesen konnte, ohne ihren Inhalt.
    unreadable: Vec<String>,
}

/// Der Posteingang, wie er beim Öffnen war.
struct Inbox {
    mails: u32,
    validity: Option<u32>,
    next_uid: Option<u32>,
    change: Option<u64>,
}

type Flags = BTreeMap<u32, Vec<String>>;

impl Probe {
    // ---------- Bericht ----------

    fn section(&mut self, title: &str) {
        let _ = write!(self.report, "\n{title}\n");
    }

    fn line(&mut self, text: &str) {
        let _ = writeln!(self.report, "  {text}");
    }

    fn failed(&mut self, what: &str, error: &ImapError) {
        let error = self.anonymous(&error.to_string());
        self.line(&format!("✗ {what}: {error}"));
    }

    /// Texte vom Server können die eigene Adresse nennen.
    fn anonymous(&self, text: &str) -> String {
        let user = &self.account.user;
        let name = user.split('@').next().unwrap_or(user);
        text.replace(user.as_str(), "<Benutzer>")
            .replace(name, "<Benutzer>")
    }

    // ---------- Gespräch ----------

    async fn ask(&mut self, command: Command) -> Result<Reply, ImapError> {
        let result = self.connection.command(command).await;
        match &result {
            Ok(reply) => {
                let outlines = reply.unreadable.iter().map(|u| u.outline());
                self.unreadable.extend(outlines);
            }
            // Für die nächste Prüfung neu verbinden, aber nicht endlos: Zu viele
            // Anmeldungen sperrt mancher Anbieter.
            Err(ImapError::Closed(_) | ImapError::Unexpected(_)) if self.lost < 3 => {
                self.lost += 1;
                if let Ok(connection) = self.account.sign_in().await {
                    self.connection = connection;
                }
            }
            Err(_) => {}
        }
        result
    }

    async fn open_inbox(&mut self) -> Result<Reply, ImapError> {
        self.ask(Command::new("EXAMINE").string("INBOX")).await
    }

    // ---------- Prüfungen ----------

    async fn connection(&mut self, start: Instant) {
        let took = millis(start);
        self.section("Verbindung");
        let method = match self.connection.method() {
            SignIn::Plain => "AUTHENTICATE PLAIN",
            SignIn::Login => "LOGIN",
        };
        let encryption = self.connection.encryption().unwrap_or("unbekannt");
        self.line(&format!(
            "✓ Angemeldet mit {method} über {encryption}, {took}"
        ));
        if !self.connection.capabilities().has("ID") {
            return;
        }
        match self.ask(Command::new("ID NIL")).await {
            Ok(reply) => {
                let about = reply.responses.iter().find_map(|r| match r {
                    Response::Id(Some(about)) => Some(about),
                    _ => None,
                });
                let known: Vec<_> = ["vendor", "name", "version"]
                    .iter()
                    .filter_map(|key| about?.get(*key))
                    .map(|value| value.as_ref())
                    .collect();
                if !known.is_empty() {
                    let known = self.anonymous(&known.join(" "));
                    self.line(&format!("Server: {known}"));
                }
            }
            Err(e) => self.failed("Auskunft über den Server (ID)", &e),
        }
    }

    fn capabilities(&mut self) {
        self.section("Erweiterungen");
        let offered = self.connection.capabilities().clone();
        for (name, purpose) in WANTED {
            // QRESYNC schließt CONDSTORE ein, auch wenn der Server es nicht eigens nennt.
            let implied = *name == "CONDSTORE" && offered.has("QRESYNC");
            let mark = if offered.has(name) || implied {
                "✓"
            } else {
                "–"
            };
            self.line(&format!("{mark} {name}: {purpose}"));
        }
        let all: Vec<_> = offered.iter().collect();
        self.line(&format!("Alle: {}", all.join(" ")));
    }

    async fn folders(&mut self) {
        self.section("Ordner");
        let list = Command::new("LIST").string("").string("*");
        let reply = match self.ask(list).await {
            Ok(reply) => reply,
            Err(e) => return self.failed("Liste", &e),
        };
        let folders: Vec<_> = reply
            .responses
            .into_iter()
            .filter_map(|r| match r {
                Response::MailboxData(MailboxDatum::List(folder)) => Some(folder),
                _ => None,
            })
            .collect();
        let delimiter = folders.iter().find_map(|f| f.delimiter.as_deref());
        let (closed, open): (Vec<_>, Vec<_>) = folders
            .iter()
            .partition(|f| f.name_attributes.contains(&NameAttribute::NoSelect));
        self.line(&format!(
            "{} Ordner, dazu {} ohne Inhalt; Trennzeichen {}",
            open.len(),
            closed.len(),
            delimiter.unwrap_or("keines")
        ));
        let encoded = open.iter().filter(|f| f.name.contains('&')).count();
        let raw = open.iter().filter(|f| !f.name.is_ascii()).count();
        self.line(&format!(
            "Namen mit Umlauten: {encoded} wie bei IMAP üblich, {raw} abweichend in UTF-8"
        ));

        for (role, attribute, names) in ROLES {
            let last = |name: &str| {
                let last = delimiter.and_then(|d| name.rsplit(d).next());
                last.unwrap_or(name).to_owned()
            };
            let told = open.iter().find(|f| f.name_attributes.contains(attribute));
            let guessed = open
                .iter()
                .find(|f| names.contains(&last(&f.name).to_ascii_lowercase().as_str()));
            match (told, guessed) {
                (Some(_), _) => self.line(&format!("✓ {role}: vom Server genannt")),
                (None, Some(folder)) => {
                    self.line(&format!(
                        "✓ {role}: am Namen erkannt ({})",
                        last(&folder.name)
                    ));
                }
                // „Alle Nachrichten“ gibt es nur bei Gmail.
                (None, None) if names.is_empty() => {}
                (None, None) => self.line(&format!("– {role}: nicht erkannt")),
            }
        }

        let items = if self.connection.capabilities().has("CONDSTORE") {
            "(MESSAGES UIDNEXT UIDVALIDITY UNSEEN HIGHESTMODSEQ)"
        } else {
            "(MESSAGES UIDNEXT UIDVALIDITY UNSEEN)"
        };
        let start = Instant::now();
        let (mut largest, mut refused, mut incomplete) = (0, 0, 0);
        for folder in &open {
            let status = Command::new("STATUS").string(&folder.name).raw(items);
            let Ok(reply) = self.ask(status).await else {
                refused += 1;
                continue;
            };
            let values = reply.responses.iter().find_map(|r| match r {
                Response::MailboxData(MailboxDatum::Status { status, .. }) => Some(&status[..]),
                _ => None,
            });
            let values = values.unwrap_or_default();
            let has = |wanted: fn(&StatusAttribute) -> bool| values.iter().any(wanted);
            if !has(|v| matches!(v, StatusAttribute::UidNext(_)))
                || !has(|v| matches!(v, StatusAttribute::UidValidity(_)))
            {
                incomplete += 1;
            }
            for value in values {
                if let StatusAttribute::Messages(count) = value {
                    largest = largest.max(*count);
                }
            }
        }
        self.line(&format!(
            "Stand jedes Ordners einzeln: {}; {refused} abgelehnt, {incomplete} unvollständig; \
             der größte hat {largest} Mails",
            millis(start)
        ));
    }

    async fn inbox(&mut self) -> Result<Inbox, ImapError> {
        self.section("Posteingang");
        let reply = self.open_inbox().await?;
        let mut inbox = Inbox {
            mails: 0,
            validity: None,
            next_uid: None,
            change: None,
        };
        for response in &reply.responses {
            match response {
                Response::MailboxData(MailboxDatum::Exists(count)) => inbox.mails = *count,
                Response::Data { outcome, .. } => match outcome.code {
                    Some(ResponseCode::UidValidity(value)) => inbox.validity = Some(value),
                    Some(ResponseCode::UidNext(value)) => inbox.next_uid = Some(value),
                    Some(ResponseCode::HighestModSeq(value)) => inbox.change = Some(value),
                    _ => {}
                },
                _ => {}
            }
        }
        let known = |known: bool| if known { "ja" } else { "nein" };
        self.line(&format!(
            "{} Mails; UIDVALIDITY {}, UIDNEXT {}, HIGHESTMODSEQ {}; nur zum Lesen geöffnet: {}",
            inbox.mails,
            known(inbox.validity.is_some()),
            known(inbox.next_uid.is_some()),
            known(inbox.change.is_some()),
            known(reply.code == Some(ResponseCode::ReadOnly)),
        ));
        Ok(inbox)
    }

    /// Holt die neuesten Mails, wie es der Abgleich tun wird, und merkt sich ihre
    /// Markierungen.
    async fn mails(&mut self, inbox: &Inbox) -> Flags {
        let mut flags = Flags::new();
        let (mut ids, mut linked, mut asked) = (0, 0, 0);
        let mut texts = Vec::new();
        let start = Instant::now();
        let mut first_page = None;
        let mut last = inbox.mails;
        let unreadable = self.unreadable.len();
        while last > 0 && asked < MAILS {
            let first = last.saturating_sub(PAGE - 1).max(1);
            let fetch = Command::new("FETCH").raw(&format!("{first}:{last}")).raw(
                "(UID FLAGS INTERNALDATE RFC822.SIZE ENVELOPE BODYSTRUCTURE \
                 BODY.PEEK[HEADER.FIELDS (REFERENCES)])",
            );
            let reply = match self.ask(fetch).await {
                Ok(reply) => reply,
                Err(e) => {
                    self.failed("Mails holen", &e);
                    break;
                }
            };
            asked += last - first + 1;
            for mail in reply.fetched() {
                let Some(uid) = uid(mail) else { continue };
                let mut mail_linked = false;
                for value in mail {
                    match value {
                        AttributeValue::Flags(names) => {
                            flags.insert(uid, sorted(names));
                        }
                        AttributeValue::Envelope(envelope) => {
                            ids += u32::from(envelope.message_id.is_some());
                            mail_linked |= envelope.in_reply_to.is_some();
                        }
                        AttributeValue::BodySection { data, .. } => {
                            mail_linked |= data.as_ref().is_some_and(|d| d.len() > 4);
                        }
                        AttributeValue::BodyStructure(structure) => {
                            texts.push((uid, text_part(structure, "")));
                        }
                        _ => {}
                    }
                }
                linked += u32::from(mail_linked);
            }
            first_page.get_or_insert_with(|| millis(start));
            last = first - 1;
        }
        let read = flags.len();
        self.line(&format!(
            "{read} von {asked} neuesten Mails gelesen in {}, die ersten {PAGE} in {}",
            millis(start),
            first_page.unwrap_or_default()
        ));
        self.line(&format!(
            "{} davon unlesbar; {ids} mit Message-ID, {linked} mit Verweis auf eine andere Mail",
            self.unreadable.len() - unreadable
        ));

        texts.sort_unstable_by(|a, b| b.cmp(a));
        let without = texts.iter().filter(|(_, part)| part.is_none()).count();
        let start = Instant::now();
        let (mut found, mut empty) = (0, 0);
        let parts = texts
            .iter()
            .filter_map(|(uid, part)| Some((*uid, part.as_ref()?)));
        for (uid, part) in parts.take(TEXTS) {
            let fetch = Command::new("UID FETCH")
                .raw(&uid.to_string())
                .raw(&format!("(UID BODY.PEEK[{part}]<0.2048>)"));
            match self.ask(fetch).await {
                Ok(reply) => {
                    let has_text = reply.fetched().flatten().any(|v| {
                        matches!(v, AttributeValue::BodySection { data: Some(d), .. } if !d.is_empty())
                    });
                    *(if has_text { &mut found } else { &mut empty }) += 1;
                }
                Err(e) => {
                    self.failed("Anfang eines Textes holen", &e);
                    break;
                }
            }
        }
        self.line(&format!(
            "Anfang des Textes: {found} geholt, {empty} leer in {}; {without} Mails ganz ohne Text",
            millis(start)
        ));
        flags
    }

    async fn changes(&mut self, inbox: &Inbox) {
        self.section("Änderungen finden");
        if inbox.mails > 0 {
            let first = inbox.mails.saturating_sub(FLAGS - 1).max(1);
            let start = Instant::now();
            let fetch = Command::new("FETCH")
                .raw(&format!("{first}:{}", inbox.mails))
                .raw("(UID FLAGS)");
            match self.ask(fetch).await {
                Ok(reply) => self.line(&format!(
                    "✓ Nummern und Markierungen von {} Mails: {}",
                    reply.fetched().count(),
                    millis(start)
                )),
                Err(e) => self.failed("Nummern und Markierungen", &e),
            }
        }
        let offered = self.connection.capabilities().clone();
        let has_qresync = offered.has("QRESYNC");
        let Some(change) = inbox
            .change
            .filter(|_| has_qresync || offered.has("CONDSTORE"))
        else {
            return self.line("– Nur Geändertes (CONDSTORE): kann der Server nicht");
        };
        let start = Instant::now();
        let fetch =
            Command::new("UID FETCH 1:* (UID FLAGS)").raw(&format!("(CHANGEDSINCE {change})"));
        match self.ask(fetch).await {
            Ok(reply) => self.line(&format!(
                "✓ Nur Geändertes (CONDSTORE): {} Mails, {}",
                reply.fetched().count(),
                millis(start)
            )),
            Err(e) => self.failed("Nur Geändertes (CONDSTORE)", &e),
        }
        let Some(validity) = inbox.validity.filter(|_| has_qresync) else {
            return self.line("– Gelöschtes (QRESYNC): kann der Server nicht");
        };
        // Gilt nur für diese Verbindung und ändert nichts am Postfach.
        if let Err(e) = self.ask(Command::new("ENABLE QRESYNC")).await {
            return self.failed("QRESYNC einschalten", &e);
        }
        let examine = Command::new("EXAMINE").string("INBOX").raw(&format!(
            "(QRESYNC ({validity} {}))",
            change.saturating_sub(1).max(1)
        ));
        match self.ask(examine).await {
            Ok(reply) => {
                let vanished = |r: &&Response<'_>| matches!(r, Response::Vanished { .. });
                let answers = reply.responses.iter().filter(vanished).count();
                self.line(&format!(
                    "✓ Gelöschtes (QRESYNC): angenommen, {answers} Antworten mit Gelöschtem"
                ));
            }
            Err(e) => self.failed("Gelöschtes (QRESYNC)", &e),
        }
    }

    async fn search(&mut self) {
        self.section("Suche");
        if let Err(e) = self.open_inbox().await {
            return self.failed("Posteingang öffnen", &e);
        }
        for (what, command) in [
            (
                "Einfache Suche",
                Command::new("UID SEARCH SUBJECT").string("re"),
            ),
            (
                "Suche mit Umlaut",
                Command::new("UID SEARCH CHARSET UTF-8 SUBJECT").string("ü"),
            ),
        ] {
            let start = Instant::now();
            match self.ask(command).await {
                Ok(reply) => {
                    let hits: usize = reply
                        .responses
                        .iter()
                        .map(|r| match r {
                            Response::MailboxData(MailboxDatum::Search(uids)) => uids.len(),
                            _ => 0,
                        })
                        .sum();
                    self.line(&format!("✓ {what}: {hits} Treffer, {}", millis(start)));
                }
                Err(e) => self.failed(what, &e),
            }
        }
    }

    async fn unchanged(&mut self, before: &Flags) {
        self.section("Nichts verändert?");
        let (Some((first, _)), Some((last, _))) =
            (before.first_key_value(), before.last_key_value())
        else {
            return self.line("Der Posteingang ist leer.");
        };
        if let Err(e) = self.open_inbox().await {
            return self.failed("Posteingang öffnen", &e);
        }
        let fetch = Command::new("UID FETCH")
            .raw(&format!("{first}:{last}"))
            .raw("(UID FLAGS)");
        let reply = match self.ask(fetch).await {
            Ok(reply) => reply,
            Err(e) => return self.failed("Vergleich", &e),
        };
        let mut after = Flags::new();
        for mail in reply.fetched() {
            for value in mail {
                if let (Some(uid), AttributeValue::Flags(names)) = (uid(mail), value) {
                    after.insert(uid, sorted(names));
                }
            }
        }
        let changed = before
            .iter()
            .filter(|(uid, flags)| after.get(uid) != Some(flags))
            .count();
        self.line(&if changed == 0 {
            format!(
                "✓ Alle {} Mails haben dieselben Markierungen wie vorher.",
                before.len()
            )
        } else {
            format!(
                "✗ {changed} von {} Mails sind anders als vorher. Lief nebenher ein anderes \
                 Mailprogramm? Sonst bitte melden.",
                before.len()
            )
        });
    }

    fn deviations(&mut self) {
        self.section("Abweichungen");
        if self.lost > 0 {
            self.line(&format!("✗ Verbindung {}-mal verloren", self.lost));
        }
        if self.unreadable.is_empty() {
            return self.line("✓ Daylane konnte jede Antwort lesen.");
        }
        self.line(&format!(
            "✗ {} Antworten nicht lesbar, hier ohne ihren Inhalt:",
            self.unreadable.len()
        ));
        for outline in self.unreadable.clone().iter().take(SHOWN) {
            let outline = self.anonymous(outline);
            self.line(&format!("  {outline}"));
        }
    }
}

fn millis(start: Instant) -> String {
    format!("{} ms", start.elapsed().as_millis())
}

fn uid(mail: &[AttributeValue<'_>]) -> Option<u32> {
    mail.iter().find_map(|value| match value {
        AttributeValue::Uid(uid) => Some(*uid),
        _ => None,
    })
}

/// `\Recent` zählt nicht: Das setzt der Server für jede Verbindung neu.
fn sorted(flags: &[impl AsRef<str>]) -> Vec<String> {
    let mut flags: Vec<_> = flags
        .iter()
        .map(|flag| flag.as_ref().to_owned())
        .filter(|flag| !flag.eq_ignore_ascii_case("\\Recent"))
        .collect();
    flags.sort_unstable();
    flags
}

/// Nummer des ersten Textteils, der kein Anhang ist, etwa `1.2`. `path` ist die
/// Nummer des Teils darüber.
fn text_part(structure: &BodyStructure<'_>, path: &str) -> Option<String> {
    match structure {
        BodyStructure::Text { common, .. } => {
            let attached = common
                .disposition
                .as_ref()
                .is_some_and(|d| d.ty.eq_ignore_ascii_case("attachment"));
            // Eine Mail aus einem einzigen Teil hat ihn unter der Nummer 1.
            (!attached).then(|| if path.is_empty() { "1" } else { path }.to_owned())
        }
        BodyStructure::Multipart { bodies, .. } => bodies.iter().zip(1..).find_map(|(body, n)| {
            let dot = if path.is_empty() { "" } else { "." };
            text_part(body, &format!("{path}{dot}{n}"))
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::{TestServer, USER};

    const PLAIN: &str = "From: Geheimer Absender <bernd@example.org>\n\
        Subject: =?utf-8?q?Geheimer_Betreff_f=C3=BCr_Anna?=\nMessage-ID: <1@example.org>\n\n\
        Geheimer Text\n";
    const NESTED: &str = "From: bernd@example.org\nSubject: Re: Geheim\n\
        Message-ID: <2@example.org>\nReferences: <1@example.org>\nMIME-Version: 1.0\n\
        Content-Type: multipart/mixed; boundary=a\n\n--a\n\
        Content-Type: multipart/alternative; boundary=b\n\n--b\n\
        Content-Type: text/plain\n\nGeheim\n--b\nContent-Type: text/html\n\n<p>Geheim</p>\n--b--\n\
        --a\nContent-Type: application/pdf; name=\"Geheim.pdf\"\n\
        Content-Disposition: attachment\n\nx\n--a--\n";

    async fn report(server: &TestServer) -> String {
        run(Account {
            connector: Connector::trusting(server.roots()).unwrap(),
            server: Server::new("localhost", server.port).unwrap(),
            user: USER.to_owned(),
            password: server.password().to_owned(),
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn reads_everything_changes_nothing_and_keeps_secrets() {
        let Some(server) = TestServer::start() else {
            return;
        };
        server.deliver("", PLAIN);
        server.deliver("", NESTED);
        server.deliver("Geheimer Ordner", PLAIN);
        let report = report(&server).await;

        assert!(!report.contains('✗'), "{report}");
        for expected in [
            "✓ QRESYNC",
            "✓ Entwürfe: vom Server genannt",
            "2 von 2 neuesten Mails gelesen",
            "0 davon unlesbar; 2 mit Message-ID, 1 mit Verweis",
            "2 geholt, 0 leer",
            "✓ Suche mit Umlaut: 1 Treffer",
            "✓ Alle 2 Mails haben dieselben Markierungen",
            "✓ Daylane konnte jede Antwort lesen.",
        ] {
            assert!(report.contains(expected), "{expected} fehlt:\n{report}");
        }
        for secret in ["Geheim", "example.org", "anna", server.password()] {
            assert!(
                !report.contains(secret),
                "{secret} steht im Bericht:\n{report}"
            );
        }
        assert_eq!(server.untouched(""), 2);
        assert_eq!(server.untouched("Geheimer Ordner"), 1);
    }

    #[tokio::test]
    async fn copes_with_a_server_without_extensions() {
        let Some(server) = TestServer::start_with("imap_capability = IMAP4rev1\n") else {
            return;
        };
        let report = report(&server).await;
        assert!(!report.contains('✗'), "{report}");
        assert!(report.contains("– MOVE"), "{report}");
        assert!(report.contains("Der Posteingang ist leer."), "{report}");
    }

    #[test]
    fn finds_the_text_among_the_parts() {
        let part = |structure: &str| {
            let answer = format!("* 1 FETCH (BODYSTRUCTURE {structure})\r\n");
            let Ok((_, Response::Fetch(_, values))) = Response::parse(answer.as_bytes()) else {
                panic!("{answer}")
            };
            let AttributeValue::BodyStructure(structure) = &values[0] else {
                panic!()
            };
            text_part(structure, "")
        };
        let text = r#"("text" "plain" NIL NIL NIL "7bit" 1 1)"#;
        let pdf = r#"("application" "pdf" NIL NIL NIL "base64" 1)"#;
        let attached = r#"("text" "plain" NIL NIL NIL "7bit" 1 1 NIL ("attachment" NIL) NIL NIL)"#;
        assert_eq!(part(text).as_deref(), Some("1"));
        assert_eq!(part(pdf), None);
        assert_eq!(part(attached), None);
        let mail = format!(r#"({pdf}({attached}{text} "mixed") "mixed")"#);
        assert_eq!(part(&mail).as_deref(), Some("2.2"));
    }
}
