//! Mail-Regeln: Bedingungen, Aktionen und ihre Auswertung.
//!
//! Alles hier ist reine Berechnung ohne Datenbank und Netz. Die Vorschau in den
//! Einstellungen und der Lauf nach dem Abgleich (`sync/rules.rs`) nutzen
//! dieselben Funktionen, damit sie nie Verschiedenes sagen.
//!
//! - Regeln gelten der Reihe nach, jede passende trägt bei.
//! - Eine Mail wird höchstens einmal verschoben: Die erste Regel, die das will,
//!   gewinnt. Spätere dürfen sie noch markieren und kennzeichnen.
//! - Fehlt einer passenden Regel der Zielordner, tut sie nichts, und die Mail
//!   bleibt im Posteingang. Sonst griffe eine spätere Regel, etwa eine mit
//!   Papierkorb, nach einer Mail, die ihr nie zugedacht war.
//! - Endgültig löschen kann keine Regel.
//! - Eine Regel mit Wartezeit (`Wait`) gilt nicht beim Eintreffen, sondern
//!   später, wenn die Mail alt genug und unberührt ist.
//! - Fehlt ein Mailtext oder der Kontaktbestand und hängt die Entscheidung
//!   davon ab, gibt es kein Ergebnis, sondern `Missing`. Wo eine andere
//!   Bedingung schon entscheidet, muss nichts geladen werden.
//! - Gibt es ein Label nicht mehr, nach dem eine Bedingung fragt, ist offen, ob
//!   sie zutrifft. Entscheiden die übrigen nicht dagegen, gilt dasselbe wie beim
//!   fehlenden Zielordner.
//! - Zu jeder Änderung lässt sich sagen, welche Regel sie wollte und welche
//!   Bedingungen dafür zutrafen (`Outcome::steps`); das steht im Protokoll.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::civil;
use crate::model::{Message, Recipient, has_category, same_category};
use crate::senders::looks_like_person;
use crate::text::collapse_whitespace;
use crate::texts;

/// Version des gespeicherten Formats.
const VERSION: u32 = 1;
/// Längster erlaubter Name einer Regel, in Zeichen.
const MAX_NAME: usize = 100;
/// Längster Vergleichstext, in Zeichen.
const MAX_VALUE: usize = 500;
/// So tief dürfen Gruppen ineinander stecken.
const MAX_DEPTH: usize = 6;
/// So viele Vergleiche darf eine Regel insgesamt enthalten.
const MAX_TESTS: usize = 500;
/// Längster Name einer Kategorie, in Zeichen.
const MAX_CATEGORY: usize = 100;
/// So viele Kategorien darf eine Regel vergeben.
const MAX_CATEGORIES: usize = 20;
/// So viele Labels darf eine Regel vergeben; mehr nimmt Gmail nicht auf einmal an.
const MAX_LABELS: usize = 100;
/// Längste Wartezeit, in Tagen.
const MAX_WAIT_DAYS: u32 = 365;

/// Wie viele Einträge einer Gruppe zutreffen müssen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupMode {
    All,
    Any,
    None,
}

/// Vergleich mit einem Text, ohne Rücksicht auf Groß- und Kleinschreibung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextMatch {
    Contains,
    Equals,
    StartsWith,
    EndsWith,
    /// Nur bei Adressen: alles hinter dem `@`, samt Subdomains.
    Domain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Importance {
    Low,
    Normal,
    High,
}

/// Wie die eigene Adresse in der Mail steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Addressing {
    /// Unter „An“.
    Direct,
    /// Unter „Cc“ und nicht unter „An“.
    Copy,
    /// Gar nicht, etwa bei Verteilern oder Bcc.
    Unlisted,
}

/// Wer hinter einem Absender steckt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SenderKind {
    Person,
    Automatic,
}

/// Ein Knoten im Baum der Bedingungen. Bei mehreren `values` genügt einer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Condition {
    Group {
        mode: GroupMode,
        items: Vec<Condition>,
    },
    /// Name oder Adresse des Absenders.
    From {
        matching: TextMatch,
        values: Vec<String>,
    },
    /// Name oder Adresse eines Empfängers unter „An“ oder „Cc“.
    To {
        matching: TextMatch,
        values: Vec<String>,
    },
    Subject {
        matching: TextMatch,
        values: Vec<String>,
    },
    /// Text der Mail samt Zitaten; kennt nur `TextMatch::Contains`.
    Body {
        matching: TextMatch,
        values: Vec<String>,
    },
    Attachments {
        present: bool,
    },
    Importance {
        level: Importance,
    },
    Addressed {
        how: Addressing,
    },
    /// Die Adresse des Absenders steht in den Kontakten.
    Contact {
        known: bool,
    },
    /// Mensch oder automatisch, wie in „Angekommen“.
    Sender {
        kind: SenderKind,
    },
    /// Trägt eines dieser eigenen Labels, nach ID; Labels darunter zählen nicht. Nur bei Gmail.
    #[serde(rename_all = "camelCase")]
    Label {
        label_ids: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum RuleAction {
    MarkRead,
    Flag,
    /// Kategorien ergänzen; vorhandene bleiben.
    Categorize {
        categories: Vec<String>,
    },
    /// Eigene Labels vergeben, nach ihrer ID; vorhandene bleiben. Nur bei Gmail.
    #[serde(rename_all = "camelCase")]
    Label {
        label_ids: Vec<String>,
    },
    Archive,
    /// Nach „Gelöschte Elemente“.
    Trash,
    #[serde(rename_all = "camelCase")]
    Move {
        folder_id: String,
    },
}

impl RuleAction {
    fn moves(&self) -> bool {
        !matches!(
            self,
            RuleAction::MarkRead
                | RuleAction::Flag
                | RuleAction::Categorize { .. }
                | RuleAction::Label { .. }
        )
    }
}

/// Wartezeit einer Regel. Gekennzeichnete Mails bleiben liegen: Wer eine
/// kennzeichnet, braucht sie noch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wait {
    /// So viele Tage nach dem Eintreffen.
    pub days: u32,
    /// Nur, wenn die Mail dann gelesen ist.
    pub only_read: bool,
}

/// Zeit einer Mail in Sekunden seit 1970; Bruchteile zählen nicht.
fn received_seconds(at: &str) -> Option<i64> {
    let whole = at.split('.').next()?.trim_end_matches('Z');
    civil::parse_wall(whole)
}

impl Wait {
    /// Was bis dahin (UTC) eintraf, hat zu `now` (Sekunden seit 1970) lange genug gewartet.
    pub fn cutoff(self, now: i64) -> i64 {
        now - i64::from(self.days) * 86_400
    }

    fn is_over(self, message: &Message, now: i64) -> bool {
        message
            .received_at
            .as_deref()
            .and_then(received_seconds)
            .is_some_and(|at| at <= self.cutoff(now))
            && (!self.only_read || message.is_read.unwrap_or(true))
            && message.flag_status.as_deref() != Some("flagged")
    }
}

/// Was eine Regel prüft und tut; so liegt sie als JSON in der Datenbank.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Definition {
    pub version: u32,
    pub when: Condition,
    pub actions: Vec<RuleAction>,
    /// Trifft die Regel zu, gelten die folgenden nicht mehr.
    pub stop: bool,
    /// Erst später anwenden; `None`: gleich beim Eintreffen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<Wait>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// `None`, wenn diese Version von Daylane die Regel nicht lesen kann.
    pub definition: Option<Definition>,
}

/// Ordner des Postfachs, soweit Regeln sie als Ziel brauchen.
#[derive(Debug, Clone, Default)]
pub struct Targets {
    /// Alle Ordner, in die eine Regel verschieben kann, ohne `trashed`.
    pub folders: HashSet<String>,
    /// Gelöschte Ordner, die noch unter „Gelöschte Elemente“ liegen. Dorthin
    /// verschiebt keine Regel, sonst landete neue Post unbemerkt im Papierkorb.
    pub trashed: HashSet<String>,
    pub archive: Option<String>,
    pub trash: Option<String>,
    /// Name von `trash` im Postfach.
    pub trash_name: Option<String>,
    /// Ordner, in die keine empfangenen Mails gehören: Posteingang, Entwürfe, Postausgang.
    pub forbidden: HashSet<String>,
    /// IDs der eigenen Labels; leer, wo es keine gibt.
    pub labels: HashSet<String>,
}

impl Targets {
    fn require_labels(&self, ids: &[String]) -> Result<(), String> {
        if ids.iter().all(|id| self.labels.contains(id)) {
            Ok(())
        } else {
            Err(texts::folders::label_gone().into())
        }
    }

    /// Wohin die Aktion verschiebt; `Err` nennt, was fehlt, auch ein Label, `Ok(None)`: bleibt
    /// liegen.
    fn destination(&self, action: &RuleAction) -> Result<Option<&str>, String> {
        match action {
            RuleAction::MarkRead | RuleAction::Flag | RuleAction::Categorize { .. } => Ok(None),
            RuleAction::Label { label_ids } => self.require_labels(label_ids).map(|()| None),
            RuleAction::Archive => self
                .archive
                .as_deref()
                .map(Some)
                .ok_or_else(|| texts::mail::no_archive().into()),
            RuleAction::Trash => self
                .trash
                .as_deref()
                .map(Some)
                .ok_or_else(|| texts::folders::trash_missing(self.trash_name())),
            RuleAction::Move { folder_id } => self
                .folders
                .get(folder_id)
                .map(|id| Some(id.as_str()))
                .ok_or_else(|| {
                    if self.trashed.contains(folder_id) {
                        texts::rules::target_in_trash(self.trash_name())
                    } else {
                        texts::mail::target_gone().into()
                    }
                }),
        }
    }

    fn trash_name(&self) -> &str {
        self.trash_name
            .as_deref()
            .unwrap_or_else(|| texts::folders::deleted_items())
    }
}

impl Definition {
    /// Liest eine gespeicherte Definition; `None` bei unbekanntem Format.
    pub fn parse(json: &str) -> Option<Self> {
        serde_json::from_str::<Self>(json)
            .ok()
            .filter(|d| d.version == VERSION)
    }

    /// Prüft eine Definition aus der Oberfläche und nennt den ersten Fehler.
    pub fn validate(&self, targets: &Targets) -> Result<(), String> {
        self.validate_conditions()?;
        if self.actions.is_empty() && !self.stop {
            return Err(texts::rules::no_action().into());
        }
        if self.actions.iter().filter(|a| a.moves()).count() > 1 {
            return Err(texts::rules::one_place().into());
        }
        if let Some(problem) = self.problem(targets) {
            return Err(problem);
        }
        for action in &self.actions {
            match action {
                RuleAction::Move { folder_id } if targets.forbidden.contains(folder_id) => {
                    return Err(texts::rules::target_not_allowed().into());
                }
                RuleAction::Categorize { categories } => validate_categories(categories)?,
                RuleAction::Label { label_ids } if label_ids.is_empty() => {
                    return Err(texts::rules::no_label_chosen().into());
                }
                _ => {}
            }
        }
        if self.given_labels().collect::<HashSet<_>>().len() > MAX_LABELS {
            return Err(texts::rules::too_many_labels(MAX_LABELS));
        }
        if let Some(wait) = self.wait {
            if !(1..=MAX_WAIT_DAYS).contains(&wait.days) {
                return Err(texts::rules::wait_range(MAX_WAIT_DAYS));
            }
            if self.stop {
                // Die folgenden Regeln waren da längst an der Reihe.
                return Err(texts::rules::wait_cannot_stop().into());
            }
        }
        Ok(())
    }

    /// Wie `validate`, aber nur die Bedingungen; das genügt für die Vorschau.
    pub fn validate_conditions(&self) -> Result<(), String> {
        if self.version != VERSION {
            return Err(texts::rules::unknown_format().into());
        }
        let mut tests = 0;
        check(&self.when, 1, &mut tests)?;
        if tests > MAX_TESTS {
            return Err(texts::rules::too_many_conditions().into());
        }
        if !has_positive(&self.when) {
            // Nur Ausnahmen träfen fast jede Mail.
            return Err(texts::rules::only_exceptions().into());
        }
        Ok(())
    }

    /// Warum die Regel gerade nicht arbeiten kann, etwa ohne ihren Zielordner.
    pub fn problem(&self, targets: &Targets) -> Option<String> {
        let of_action = |a| targets.destination(a).err();
        let of_condition = || targets.require_labels(&self.asked_labels()).err();
        self.actions
            .iter()
            .find_map(of_action)
            .or_else(of_condition)
    }

    pub fn matches(&self, facts: &Facts) -> Result<bool, Missing> {
        matches(&self.when, facts)
    }

    /// Fragt eine Bedingung nach den Kontakten?
    pub fn asks_for_contacts(&self) -> bool {
        fn asks(condition: &Condition) -> bool {
            match condition {
                Condition::Group { items, .. } => items.iter().any(asks),
                Condition::Contact { .. } => true,
                _ => false,
            }
        }
        asks(&self.when)
    }

    pub fn categorizes(&self) -> bool {
        let categorize = |a: &RuleAction| matches!(a, RuleAction::Categorize { .. });
        self.actions.iter().any(categorize)
    }

    /// IDs der Labels, die sie vergibt.
    pub fn given_labels(&self) -> impl Iterator<Item = &str> {
        let labels = self.actions.iter().flat_map(|action| match action {
            RuleAction::Label { label_ids } => label_ids.as_slice(),
            _ => &[],
        });
        labels.map(String::as_str)
    }

    /// IDs der Labels, nach denen ihre Bedingungen fragen.
    pub fn asked_labels(&self) -> Vec<String> {
        fn collect(condition: &Condition, ids: &mut Vec<String>) {
            match condition {
                Condition::Group { items, .. } => items.iter().for_each(|c| collect(c, ids)),
                Condition::Label { label_ids } => ids.extend_from_slice(label_ids),
                _ => {}
            }
        }
        let mut ids = Vec::new();
        collect(&self.when, &mut ids);
        ids
    }

    /// Hat sie mit Labels zu tun?
    pub fn uses_labels(&self) -> bool {
        let gives = |a: &RuleAction| matches!(a, RuleAction::Label { .. });
        self.actions.iter().any(gives) || !self.asked_labels().is_empty()
    }

    /// Fehlt ihr inzwischen eines ihrer Labels?
    fn lacks_label(&self, facts: &Facts) -> bool {
        let asked = self.asked_labels();
        let mut all = asked.iter().map(String::as_str).chain(self.given_labels());
        all.any(|id| !facts.own_labels.contains(id))
    }

    pub fn moves(&self) -> bool {
        self.actions.iter().any(RuleAction::moves)
    }

    /// Verschiebt sie in einen bestimmten Ordner, nicht ins Archiv oder in den Papierkorb?
    pub fn moves_to_folder(&self) -> bool {
        let to_folder = |a: &RuleAction| matches!(a, RuleAction::Move { .. });
        self.actions.iter().any(to_folder)
    }

    /// Nennt eine Bedingung außerhalb der Ausnahmen diesen Absender? Dann gibt
    /// es für ihn schon eine Regel, auch wenn sie noch mehr verlangt.
    pub fn names_sender(&self, sender: &Recipient) -> bool {
        fn names(condition: &Condition, sender: &Recipient) -> bool {
            match condition {
                Condition::Group {
                    mode: GroupMode::None,
                    ..
                } => false,
                Condition::Group { items, .. } => items.iter().any(|c| names(c, sender)),
                Condition::From { matching, values } => {
                    recipient_matches(sender, *matching, values)
                }
                _ => false,
            }
        }
        names(&self.when, sender)
    }
}

pub fn validate_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err(texts::rules::no_name().into());
    }
    if name.trim().chars().count() > MAX_NAME {
        return Err(texts::rules::name_too_long(MAX_NAME));
    }
    Ok(())
}

fn validate_categories(categories: &[String]) -> Result<(), String> {
    if categories.is_empty() || categories.iter().any(|c| c.trim().is_empty()) {
        return Err(texts::rules::no_category_name().into());
    }
    if categories.len() > MAX_CATEGORIES {
        return Err(texts::rules::too_many_categories(MAX_CATEGORIES));
    }
    if categories.iter().any(|c| c.chars().count() > MAX_CATEGORY) {
        return Err(texts::rules::category_too_long(MAX_CATEGORY));
    }
    // Outlook trennt Kategorien damit.
    if categories.iter().any(|c| c.contains([',', ';'])) {
        return Err(texts::rules::category_separators().into());
    }
    Ok(())
}

fn check(condition: &Condition, depth: usize, tests: &mut usize) -> Result<(), String> {
    let (matching, values, address) = match condition {
        Condition::Group { items, .. } => {
            if depth > MAX_DEPTH {
                return Err(texts::rules::nested_too_deeply().into());
            }
            if items.is_empty() {
                return Err(texts::rules::empty_group().into());
            }
            return items.iter().try_for_each(|c| check(c, depth + 1, tests));
        }
        Condition::From { matching, values } | Condition::To { matching, values } => {
            (*matching, values, true)
        }
        Condition::Subject { matching, values } => (*matching, values, false),
        Condition::Body { matching, values } => {
            if *matching != TextMatch::Contains {
                return Err(texts::rules::body_only_contains().into());
            }
            (*matching, values, false)
        }
        Condition::Label { label_ids } => {
            *tests += label_ids.len();
            if label_ids.is_empty() {
                return Err(texts::rules::no_label_chosen().into());
            }
            return Ok(());
        }
        Condition::Attachments { .. }
        | Condition::Importance { .. }
        | Condition::Addressed { .. }
        | Condition::Contact { .. }
        | Condition::Sender { .. } => {
            *tests += 1;
            return Ok(());
        }
    };
    *tests += values.len();
    if values.is_empty() || values.iter().any(|v| needle(v, matching).is_empty()) {
        // Ein leerer Text steckt in jeder Mail.
        return Err(texts::rules::no_text().into());
    }
    if values.iter().any(|v| v.chars().count() > MAX_VALUE) {
        return Err(texts::rules::text_too_long(MAX_VALUE));
    }
    if matching == TextMatch::Domain && !address {
        return Err(texts::rules::domain_only_for_people().into());
    }
    Ok(())
}

/// Mindestens ein Vergleich steht außerhalb der Ausnahmen.
fn has_positive(condition: &Condition) -> bool {
    match condition {
        Condition::Group {
            mode: GroupMode::None,
            ..
        } => false,
        // Bei „mindestens eine“ träfe eine Ausnahme allein schon fast alles.
        Condition::Group {
            mode: GroupMode::Any,
            items,
        } => items.iter().all(has_positive),
        Condition::Group { items, .. } => items.iter().any(has_positive),
        _ => true,
    }
}

/// Was sich zur Auswertung noch nicht sagen lässt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// Der Text dieser Mail ist lokal nicht da.
    Body,
    /// Die Kontakte sind noch nie abgeglichen worden.
    Contacts,
    /// Das Label, nach dem eine Bedingung fragt, gibt es nicht mehr.
    Label,
}

/// Was Bedingungen außer der Mail selbst kennen müssen; gilt für alle Mails.
#[derive(Debug, Default)]
pub struct Known {
    /// Adresse des Kontos.
    pub own_address: String,
    /// Adressen aus den Kontakten, klein geschrieben; `None`, solange sie nicht geladen sind.
    pub contacts: Option<HashSet<String>>,
    /// Von Hand sortierte Absender, klein geschrieben; `true`: Mensch.
    pub senders: HashMap<String, bool>,
}

/// Mailtext, vorbereitet zum Vergleichen.
#[derive(Debug)]
pub struct BodyText(String);

impl BodyText {
    pub fn new(text: &str) -> Self {
        Self(normalize(&collapse_whitespace(text)))
    }
}

/// Eine Mail mit allem, wonach Bedingungen fragen können.
#[derive(Clone, Copy)]
pub struct Facts<'a> {
    pub message: &'a Message,
    /// `None`, solange er nicht geladen ist.
    pub body: Option<&'a BodyText>,
    /// IDs der eigenen Labels, die sie trägt, samt den eigenen Änderungen, die noch ausstehen.
    pub labels: &'a BTreeSet<String>,
    /// IDs aller eigenen Labels des Kontos.
    pub own_labels: &'a HashSet<String>,
    pub known: &'a Known,
}

fn matches(condition: &Condition, facts: &Facts) -> Result<bool, Missing> {
    let Facts { message, known, .. } = *facts;
    Ok(match condition {
        Condition::Group { mode, items } => {
            // Dieser Wert eines Eintrags entscheidet die Gruppe allein.
            let decisive = *mode != GroupMode::All;
            let mut missing = None;
            for item in items {
                match matches(item, facts) {
                    Ok(result) if result == decisive => return Ok(*mode == GroupMode::Any),
                    Ok(_) => {}
                    // Was sich noch laden lässt, kann trotz des Labels entscheiden.
                    Err(e) if matches!(missing, None | Some(Missing::Label)) => missing = Some(e),
                    Err(_) => {}
                }
            }
            match missing {
                Some(missing) => return Err(missing),
                None => *mode != GroupMode::Any,
            }
        }
        Condition::From { matching, values } => message
            .from
            .as_ref()
            .is_some_and(|r| recipient_matches(r, *matching, values)),
        Condition::To { matching, values } => {
            recipients(message).any(|r| recipient_matches(r, *matching, values))
        }
        Condition::Subject { matching, values } => text_matches(
            message.subject.as_deref().unwrap_or_default(),
            *matching,
            values,
        ),
        Condition::Body { values, .. } => {
            let BodyText(text) = facts.body.ok_or(Missing::Body)?;
            values
                .iter()
                .any(|v| text.contains(&normalize(&collapse_whitespace(v))))
        }
        Condition::Label { label_ids } => {
            if label_ids.iter().any(|id| facts.labels.contains(id)) {
                true
            } else if label_ids.iter().all(|id| facts.own_labels.contains(id)) {
                false
            } else {
                return Err(Missing::Label);
            }
        }
        Condition::Attachments { present } => message.has_attachments.unwrap_or(false) == *present,
        Condition::Importance { level } => {
            let actual = match message.importance.as_deref() {
                Some(i) if i.eq_ignore_ascii_case("high") => Importance::High,
                Some(i) if i.eq_ignore_ascii_case("low") => Importance::Low,
                _ => Importance::Normal,
            };
            actual == *level
        }
        Condition::Addressed { how } => {
            let own = normalize(&known.own_address);
            let listed = |list: &Option<Vec<Recipient>>| {
                list.iter()
                    .flatten()
                    .filter_map(|r| r.address.as_deref())
                    .any(|a| normalize(a) == own)
            };
            let actual = if listed(&message.to_recipients) {
                Addressing::Direct
            } else if listed(&message.cc_recipients) {
                Addressing::Copy
            } else {
                Addressing::Unlisted
            };
            actual == *how
        }
        Condition::Contact { known: wanted } => {
            let contacts = known.contacts.as_ref().ok_or(Missing::Contacts)?;
            contacts.contains(&sender_address(message)) == *wanted
        }
        Condition::Sender { kind } => {
            let address = sender_address(message);
            let person = known
                .senders
                .get(&address)
                .copied()
                .unwrap_or_else(|| looks_like_person(&address));
            person == (*kind == SenderKind::Person)
        }
    })
}

fn sender_address(message: &Message) -> String {
    let from = message.from.as_ref();
    normalize(from.and_then(|f| f.address.as_deref()).unwrap_or_default())
}

fn recipients(message: &Message) -> impl Iterator<Item = &Recipient> {
    message
        .to_recipients
        .iter()
        .chain(&message.cc_recipients)
        .flatten()
}

fn recipient_matches(recipient: &Recipient, matching: TextMatch, values: &[String]) -> bool {
    let address = recipient.address.as_deref().unwrap_or_default();
    if matching == TextMatch::Domain {
        return text_matches(address, matching, values);
    }
    [address, recipient.name.as_deref().unwrap_or_default()]
        .into_iter()
        .any(|text| text_matches(text, matching, values))
}

fn text_matches(text: &str, matching: TextMatch, values: &[String]) -> bool {
    let text = normalize(text);
    values.iter().any(|value| {
        let value = needle(value, matching);
        match matching {
            TextMatch::Contains => text.contains(&value),
            TextMatch::Equals => text == value,
            TextMatch::StartsWith => text.starts_with(&value),
            TextMatch::EndsWith => text.ends_with(&value),
            TextMatch::Domain => text.rsplit_once('@').is_some_and(|(_, host)| {
                host == value
                    || host
                        .strip_suffix(&value)
                        .is_some_and(|sub| sub.ends_with('.'))
            }),
        }
    })
}

fn normalize(text: &str) -> String {
    text.trim().to_lowercase()
}

/// Der Vergleichstext; eine Domain darf mit `@` eingegeben sein.
fn needle(value: &str, matching: TextMatch) -> String {
    let value = normalize(value);
    match matching {
        TextMatch::Domain => value.trim_start_matches('@').to_owned(),
        _ => value,
    }
}

/// Die Vergleiche außerhalb der Ausnahmen, die auf die Mail zutreffen, bei
/// mehreren Texten nur mit den passenden. Was sich ohne Mailtext nicht sagen
/// lässt, fehlt; entschieden haben dann andere.
fn reasons(condition: &Condition, facts: &Facts) -> Vec<Condition> {
    if matches(condition, facts) != Ok(true) {
        return Vec::new();
    }
    let hits = |values: &[String], single: &dyn Fn(Vec<String>) -> Condition| {
        let hit = |v: &&String| matches(&single(vec![(*v).clone()]), facts) == Ok(true);
        single(values.iter().filter(hit).cloned().collect())
    };
    let reason = match condition {
        Condition::Group {
            mode: GroupMode::None,
            ..
        } => return Vec::new(),
        Condition::Group { items, .. } => {
            return items.iter().flat_map(|c| reasons(c, facts)).collect();
        }
        &Condition::From {
            matching,
            ref values,
        } => hits(values, &|values| Condition::From { matching, values }),
        &Condition::To {
            matching,
            ref values,
        } => hits(values, &|values| Condition::To { matching, values }),
        &Condition::Subject {
            matching,
            ref values,
        } => hits(values, &|values| Condition::Subject { matching, values }),
        &Condition::Body {
            matching,
            ref values,
        } => hits(values, &|values| Condition::Body { matching, values }),
        other => other.clone(),
    };
    vec![reason]
}

/// Was eine Regel an einer Mail geändert hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Effect {
    Read,
    Flag,
    Categorize,
    Label,
    Move,
}

/// Anteil einer Regel an dem, was mit einer Mail geschah; so steht er im Protokoll.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub rule_id: String,
    /// Name zu diesem Zeitpunkt; die Regel kann inzwischen anders heißen oder fehlen.
    pub rule_name: String,
    pub effects: Vec<Effect>,
    /// Kategorien, die sie vergeben hat.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<String>,
    /// IDs der Labels, die sie vergeben hat.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// Bedingungen, die dafür zutrafen.
    pub because: Vec<Condition>,
    /// So viele Tage nach dem Eintreffen, falls die Regel gewartet hat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waited: Option<u32>,
}

/// Was mit einer Mail geschehen soll, nachdem alle Regeln sie gesehen haben.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome<'a> {
    /// Erste Regel, die sie als gelesen markiert.
    pub read_by: Option<&'a Rule>,
    /// Erste Regel, die sie kennzeichnet.
    pub flagged_by: Option<&'a Rule>,
    /// Kategorien, die dazukommen, je mit der ersten Regel, die sie vergibt.
    pub categorized_by: Vec<(&'a Rule, &'a str)>,
    /// IDs der Labels, die dazukommen, je mit der ersten Regel, die sie vergibt.
    pub labeled_by: Vec<(&'a Rule, &'a str)>,
    /// Zielordner; `None`: Die Mail bleibt im Posteingang.
    pub destination: Option<&'a str>,
    /// Regel, die über den Ort entschieden hat, auch wenn ihr Ziel fehlt.
    pub placed_by: Option<&'a Rule>,
    /// Regel, nach der keine weitere mehr galt.
    pub stopped_by: Option<&'a Rule>,
    /// Aktive Regeln mit Wartezeit, die beim Eintreffen noch nicht dran waren.
    pub later: Vec<&'a Rule>,
}

/// Wann ausgewertet wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// Beim Eintreffen; Regeln mit Wartezeit kommen später.
    Arrival,
    /// Irgendwann danach, in Sekunden seit 1970; Regeln mit Wartezeit gelten,
    /// wenn sie vorbei ist.
    At(i64),
}

impl<'a> Outcome<'a> {
    /// Ohne das, was an der Mail schon so ist.
    pub fn effective(mut self, facts: &Facts) -> Self {
        let message = facts.message;
        if message.is_read.unwrap_or(true) {
            self.read_by = None;
        }
        if message.flag_status.as_deref() == Some("flagged") {
            self.flagged_by = None;
        }
        self.categorized_by
            .retain(|(_, c)| !has_category(message.categories.as_deref(), c));
        self.labeled_by
            .retain(|(_, id)| !facts.labels.contains(*id));
        self.destination = self.destination.filter(|&d| d != message.folder_id);
        self
    }

    /// Ändert sich etwas?
    pub fn changes(&self) -> bool {
        self.read_by.is_some()
            || self.flagged_by.is_some()
            || !self.categorized_by.is_empty()
            || !self.labeled_by.is_empty()
            || self.destination.is_some()
    }

    /// Welche Regel was tut und warum.
    pub fn steps(&self, facts: &Facts) -> Vec<Step> {
        let mut steps: Vec<Step> = Vec::new();
        let placed_by = self.placed_by.filter(|_| self.destination.is_some());
        let single = [
            (placed_by, Effect::Move),
            (self.read_by, Effect::Read),
            (self.flagged_by, Effect::Flag),
        ];
        let given = |by: &[(&'a Rule, &'a str)], effect| {
            let given = by
                .iter()
                .map(move |&(rule, what)| (rule, effect, Some(what)));
            given.collect::<Vec<_>>()
        };
        for (rule, effect, what) in single
            .into_iter()
            .filter_map(|(rule, effect)| Some((rule?, effect, None)))
            .chain(given(&self.categorized_by, Effect::Categorize))
            .chain(given(&self.labeled_by, Effect::Label))
        {
            let position = steps.iter().position(|s| s.rule_id == rule.id);
            let position = position.unwrap_or_else(|| {
                let definition = rule.definition.as_ref();
                steps.push(Step {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    effects: vec![],
                    categories: vec![],
                    labels: vec![],
                    because: definition
                        .map(|d| reasons(&d.when, facts))
                        .unwrap_or_default(),
                    waited: definition.and_then(|d| d.wait).map(|w| w.days),
                });
                steps.len() - 1
            });
            let step = &mut steps[position];
            if !step.effects.contains(&effect) {
                step.effects.push(effect);
            }
            let list = match effect {
                Effect::Label => &mut step.labels,
                _ => &mut step.categories,
            };
            list.extend(what.map(str::to_owned));
        }
        steps
    }
}

/// Wertet `rules` in ihrer Reihenfolge für eine Mail aus. Pausierte Regeln
/// zählen nicht.
pub fn evaluate<'a>(
    rules: &'a [Rule],
    facts: &Facts,
    targets: &'a Targets,
    moment: Moment,
) -> Result<Outcome<'a>, Missing> {
    let mut outcome = Outcome::default();
    for rule in rules.iter().filter(|r| r.enabled) {
        let Some(definition) = &rule.definition else {
            continue;
        };
        match (definition.wait, moment) {
            (Some(_), Moment::Arrival) => {
                outcome.later.push(rule);
                continue;
            }
            (Some(wait), Moment::At(now)) if !wait.is_over(facts.message, now) => continue,
            _ => {}
        }
        match definition.matches(facts) {
            Ok(false) => continue,
            Ok(true) | Err(Missing::Label) => {}
            Err(missing) => return Err(missing),
        }
        // `targets` kann älter sein: Ein Label verschwindet vielleicht gerade erst.
        let halted = definition.problem(targets).is_some() || definition.lacks_label(facts);
        if outcome.placed_by.is_none() && definition.moves() {
            outcome.placed_by = Some(rule);
            // Fehlt ihr etwas, bleibt die Mail liegen, damit keine spätere Regel sie wegräumt.
            outcome.destination = definition
                .actions
                .iter()
                .filter(|_| !halted)
                .find_map(|a| targets.destination(a).ok().flatten());
        }
        if !halted {
            let wants = |action| definition.actions.contains(&action).then_some(rule);
            outcome.read_by = outcome.read_by.or(wants(RuleAction::MarkRead));
            outcome.flagged_by = outcome.flagged_by.or(wants(RuleAction::Flag));
            for action in &definition.actions {
                let RuleAction::Categorize { categories } = action else {
                    continue;
                };
                for category in categories {
                    let known = outcome.categorized_by.iter().map(|&(_, c)| c);
                    if !known.into_iter().any(|c| same_category(c, category)) {
                        outcome.categorized_by.push((rule, category));
                    }
                }
            }
            for id in definition.given_labels() {
                if outcome.labeled_by.iter().all(|&(_, known)| known != id) {
                    outcome.labeled_by.push((rule, id));
                }
            }
        }
        if definition.stop {
            outcome.stopped_by = Some(rule);
            break;
        }
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::tests_support::in_english;

    const ME: &str = "alex@example.org";

    fn who(name: &str, address: &str) -> Recipient {
        Recipient {
            name: Some(name.into()),
            address: Some(address.into()),
        }
    }

    fn mail() -> Message {
        Message {
            id: "m".into(),
            folder_id: "inbox".into(),
            subject: Some("Rechnung Dezember".into()),
            from: Some(who("Buchhaltung", "Rechnung@Mail.Firma.example")),
            to_recipients: Some(vec![who("Alex", "Alex@Example.org")]),
            cc_recipients: Some(vec![who("Ben Hoff", "ben@example.net")]),
            has_attachments: Some(true),
            ..Message::default()
        }
    }

    fn known(own: &str) -> Known {
        Known {
            own_address: own.into(),
            ..Known::default()
        }
    }

    /// Wertet beim Eintreffen aus; keine dieser Regeln braucht den Text.
    fn arrive<'a>(rules: &'a [Rule], message: &Message, targets: &'a Targets) -> Outcome<'a> {
        let known = known(ME);
        let facts = Facts {
            message,
            body: None,
            labels: &BTreeSet::new(),
            own_labels: &HashSet::new(),
            known: &known,
        };
        evaluate(rules, &facts, targets, Moment::Arrival).unwrap()
    }

    fn holds(condition: &Condition, message: &Message, own: &str) -> bool {
        let known = known(own);
        let facts = Facts {
            message,
            body: None,
            labels: &BTreeSet::new(),
            own_labels: &HashSet::new(),
            known: &known,
        };
        matches(condition, &facts).unwrap()
    }

    fn values(v: &[&str]) -> Vec<String> {
        v.iter().map(|&s| s.to_owned()).collect()
    }

    fn from(matching: TextMatch, v: &[&str]) -> Condition {
        Condition::From {
            matching,
            values: values(v),
        }
    }

    fn subject(v: &str) -> Condition {
        Condition::Subject {
            matching: TextMatch::Contains,
            values: values(&[v]),
        }
    }

    fn group(mode: GroupMode, items: Vec<Condition>) -> Condition {
        Condition::Group { mode, items }
    }

    fn definition(when: Condition, actions: Vec<RuleAction>) -> Definition {
        Definition {
            version: VERSION,
            when,
            actions,
            stop: false,
            wait: None,
        }
    }

    fn rule(id: &str, definition: Definition) -> Rule {
        Rule {
            id: id.into(),
            name: id.into(),
            enabled: true,
            definition: Some(definition),
        }
    }

    fn to_folder(id: &str) -> RuleAction {
        RuleAction::Move {
            folder_id: id.into(),
        }
    }

    fn targets() -> Targets {
        Targets {
            folders: ["inbox", "bills", "trash", "drafts"]
                .map(String::from)
                .into(),
            trashed: ["old"].map(String::from).into(),
            archive: None,
            trash: Some("trash".into()),
            trash_name: Some("Papierkorb".into()),
            forbidden: ["inbox", "drafts"].map(String::from).into(),
            labels: ["travel", "home"].map(String::from).into(),
        }
    }

    #[track_caller]
    fn check_match(condition: Condition, expected: bool) {
        assert_eq!(holds(&condition, &mail(), ME), expected, "{condition:?}");
    }

    #[test]
    fn sender_matches_name_or_address_without_case() {
        check_match(from(TextMatch::Contains, &["BUCHHALT"]), true);
        check_match(from(TextMatch::Contains, &["rechnung@"]), true);
        check_match(
            from(TextMatch::Equals, &["rechnung@mail.firma.example"]),
            true,
        );
        check_match(from(TextMatch::Equals, &["rechnung"]), false);
        check_match(from(TextMatch::StartsWith, &["rech"]), true);
        check_match(from(TextMatch::EndsWith, &[".example"]), true);
        // Einer von mehreren Texten genügt.
        check_match(from(TextMatch::Contains, &["anna", " buch "]), true);
        check_match(from(TextMatch::Contains, &["anna", "ben"]), false);
    }

    #[test]
    fn domain_includes_subdomains_but_not_lookalikes() {
        for ok in ["firma.example", "@firma.example", "Mail.Firma.example"] {
            check_match(from(TextMatch::Domain, &[ok]), true);
        }
        for bad in ["irma.example", "rechnung", "x.mail.firma.example"] {
            check_match(from(TextMatch::Domain, &[bad]), false);
        }
    }

    #[test]
    fn recipients_attachments_and_importance() {
        let to = |v: &str| Condition::To {
            matching: TextMatch::Contains,
            values: values(&[v]),
        };
        check_match(to("ben hoff"), true);
        check_match(to("alex@"), true);
        check_match(to("buchhaltung"), false);
        check_match(Condition::Attachments { present: true }, true);
        check_match(Condition::Attachments { present: false }, false);
        // Ohne Angabe gilt die Wichtigkeit als normal.
        for (level, expected) in [
            (Importance::Normal, true),
            (Importance::High, false),
            (Importance::Low, false),
        ] {
            check_match(Condition::Importance { level }, expected);
        }
        let urgent = Message {
            importance: Some("high".into()),
            ..mail()
        };
        let high = Condition::Importance {
            level: Importance::High,
        };
        assert!(holds(&high, &urgent, ME));
    }

    #[test]
    fn addressing_tells_direct_copy_and_unlisted_apart() {
        let how = |own: &str| {
            [Addressing::Direct, Addressing::Copy, Addressing::Unlisted]
                .into_iter()
                .filter(|&how| holds(&Condition::Addressed { how }, &mail(), own))
                .collect::<Vec<_>>()
        };
        assert_eq!(how(ME), [Addressing::Direct]);
        assert_eq!(how("BEN@example.net"), [Addressing::Copy]);
        assert_eq!(how("carla@example.net"), [Addressing::Unlisted]);
    }

    #[test]
    fn groups_nest_and_exceptions_win() {
        let bill = || subject("rechnung");
        let other = || subject("angebot");
        check_match(group(GroupMode::All, vec![bill(), other()]), false);
        check_match(group(GroupMode::Any, vec![bill(), other()]), true);
        check_match(group(GroupMode::None, vec![other()]), true);
        let except = |c| {
            group(
                GroupMode::All,
                vec![
                    group(GroupMode::Any, vec![bill(), other()]),
                    group(GroupMode::None, vec![c]),
                ],
            )
        };
        check_match(except(from(TextMatch::Contains, &["anna"])), true);
        check_match(except(from(TextMatch::Contains, &["buchhaltung"])), false);
    }

    #[test]
    fn first_move_wins_and_later_rules_may_still_mark() {
        let rules = [
            rule(
                "bills",
                definition(subject("rechnung"), vec![to_folder("bills")]),
            ),
            rule(
                "trash",
                definition(
                    subject("dezember"),
                    vec![RuleAction::Trash, RuleAction::Flag],
                ),
            ),
        ];
        let targets = targets();
        let outcome = arrive(&rules, &mail(), &targets);
        assert_eq!(outcome.destination, Some("bills"));
        assert_eq!(outcome.placed_by.map(|r| r.id.as_str()), Some("bills"));
        assert_eq!(outcome.flagged_by.map(|r| r.id.as_str()), Some("trash"));
        assert_eq!(outcome.read_by, None);
    }

    #[test]
    fn steps_name_the_rule_and_the_conditions_that_applied() {
        let when = group(
            GroupMode::All,
            vec![
                group(
                    GroupMode::Any,
                    vec![
                        from(TextMatch::Contains, &["anna", "buchhaltung"]),
                        subject("angebot"),
                    ],
                ),
                group(GroupMode::None, vec![subject("mahnung")]),
            ],
        );
        let rules = [
            rule(
                "bills",
                definition(when, vec![to_folder("bills"), RuleAction::MarkRead]),
            ),
            rule(
                "flag",
                definition(subject("rechnung"), vec![RuleAction::Flag]),
            ),
        ];
        let targets = targets();
        let unread = Message {
            is_read: Some(false),
            ..mail()
        };
        let known = known(ME);
        let (no_labels, no_own) = (BTreeSet::new(), HashSet::new());
        let facts = |message| Facts {
            message,
            body: None,
            labels: &no_labels,
            own_labels: &no_own,
            known: &known,
        };
        let steps = arrive(&rules, &unread, &targets)
            .effective(&facts(&unread))
            .steps(&facts(&unread));
        assert_eq!(
            steps,
            [
                Step {
                    rule_id: "bills".into(),
                    rule_name: "bills".into(),
                    effects: vec![Effect::Move, Effect::Read],
                    categories: vec![],
                    labels: vec![],
                    waited: None,
                    because: vec![from(TextMatch::Contains, &["buchhaltung"])],
                },
                Step {
                    rule_id: "flag".into(),
                    rule_name: "flag".into(),
                    effects: vec![Effect::Flag],
                    categories: vec![],
                    labels: vec![],
                    waited: None,
                    because: vec![subject("rechnung")],
                },
            ]
        );

        // Was schon so ist, zählt nicht als Änderung.
        let settled = Message {
            folder_id: "bills".into(),
            is_read: Some(true),
            flag_status: Some("flagged".into()),
            ..mail()
        };
        let outcome = arrive(&rules, &settled, &targets).effective(&facts(&settled));
        assert!(!outcome.changes());
        assert!(outcome.steps(&facts(&settled)).is_empty());
    }

    #[test]
    fn stop_ends_the_run_and_paused_rules_do_not_count() {
        let mut keep = definition(subject("rechnung"), vec![]);
        keep.stop = true;
        let trash = rule(
            "trash",
            definition(subject("rechnung"), vec![RuleAction::Trash]),
        );
        let mut rules = [rule("keep", keep), trash];
        let targets = targets();
        assert_eq!(arrive(&rules, &mail(), &targets).destination, None);
        rules[0].enabled = false;
        assert_eq!(arrive(&rules, &mail(), &targets).destination, Some("trash"));
    }

    #[test]
    fn missing_folder_keeps_the_mail_from_later_moves() {
        let rules = [
            rule(
                "gone",
                definition(
                    subject("rechnung"),
                    vec![to_folder("weg"), RuleAction::MarkRead],
                ),
            ),
            rule(
                "trash",
                definition(subject("rechnung"), vec![RuleAction::Trash]),
            ),
        ];
        let targets = targets();
        let outcome = arrive(&rules, &mail(), &targets);
        assert_eq!(outcome.destination, None);
        assert_eq!(
            outcome.read_by, None,
            "eine angehaltene Regel tut gar nichts"
        );
    }

    fn categorize(categories: &[&str]) -> RuleAction {
        RuleAction::Categorize {
            categories: values(categories),
        }
    }

    fn waiting(days: u32, only_read: bool, actions: Vec<RuleAction>) -> Definition {
        Definition {
            wait: Some(Wait { days, only_read }),
            ..definition(subject("rechnung"), actions)
        }
    }

    #[test]
    fn body_is_only_missing_where_it_decides() {
        let body = |v: &str| Condition::Body {
            matching: TextMatch::Contains,
            values: values(&[v]),
        };
        let known = known(ME);
        let mail = mail();
        let ask = |condition: &Condition, body: Option<&BodyText>| {
            matches(
                condition,
                &Facts {
                    message: &mail,
                    body,
                    labels: &BTreeSet::new(),
                    own_labels: &HashSet::new(),
                    known: &known,
                },
            )
        };
        use GroupMode::{All, Any, None as Nothing};
        let (yes, no) = (|| subject("rechnung"), || subject("angebot"));
        for (condition, expected) in [
            (body("frist"), Err(Missing::Body)),
            (group(All, vec![body("frist"), yes()]), Err(Missing::Body)),
            (group(All, vec![body("frist"), no()]), Ok(false)),
            (group(Any, vec![body("frist"), yes()]), Ok(true)),
            (group(Any, vec![body("frist"), no()]), Err(Missing::Body)),
            (group(Nothing, vec![body("frist"), yes()]), Ok(false)),
            (
                group(Nothing, vec![body("frist"), no()]),
                Err(Missing::Body),
            ),
        ] {
            assert_eq!(ask(&condition, None), expected, "{condition:?}");
        }
        // Umbrüche und Großschreibung zählen nicht.
        let text = BodyText::new("Bitte bis zur\n  Zahlungsfrist überweisen");
        assert_eq!(ask(&body("ZUR zahlungsfrist"), Some(&text)), Ok(true));
        assert_eq!(ask(&body("mahnung"), Some(&text)), Ok(false));
    }

    #[test]
    fn contacts_and_senders_come_from_outside_the_mail() {
        let mail = mail();
        let holds = |condition: &Condition, known: &Known| {
            matches(
                condition,
                &Facts {
                    message: &mail,
                    body: None,
                    labels: &BTreeSet::new(),
                    own_labels: &HashSet::new(),
                    known,
                },
            )
        };
        let contact = |known| Condition::Contact { known };
        let sender = |kind| Condition::Sender { kind };
        let mut known = known(ME);
        assert_eq!(holds(&contact(true), &known), Err(Missing::Contacts));
        assert_eq!(holds(&contact(false), &known), Err(Missing::Contacts));
        known.contacts = Some(HashSet::new());
        assert_eq!(holds(&contact(false), &known), Ok(true));
        known.contacts = Some(["rechnung@mail.firma.example".to_owned()].into());
        assert_eq!(holds(&contact(true), &known), Ok(true));

        assert_eq!(holds(&sender(SenderKind::Automatic), &known), Ok(true));
        // Von Hand umsortiert gilt mehr als die Adresse.
        known
            .senders
            .insert("rechnung@mail.firma.example".into(), true);
        assert_eq!(holds(&sender(SenderKind::Automatic), &known), Ok(false));
        assert_eq!(holds(&sender(SenderKind::Person), &known), Ok(true));
    }

    #[test]
    fn categories_add_up_and_name_their_rule() {
        let rules = [
            rule(
                "a",
                definition(subject("rechnung"), vec![categorize(&["Geld", "Steuer"])]),
            ),
            rule(
                "b",
                definition(
                    subject("dezember"),
                    vec![categorize(&["geld", "Winter"]), RuleAction::Flag],
                ),
            ),
        ];
        let mail = Message {
            categories: Some(values(&["STEUER"])),
            ..mail()
        };
        let known = known(ME);
        let targets = targets();
        let facts = Facts {
            message: &mail,
            body: None,
            labels: &BTreeSet::new(),
            own_labels: &HashSet::new(),
            known: &known,
        };
        let steps = arrive(&rules, &mail, &targets)
            .effective(&facts)
            .steps(&facts);
        let told: Vec<_> = steps
            .iter()
            .map(|s| {
                let categories: Vec<&str> = s.categories.iter().map(String::as_str).collect();
                (s.rule_id.as_str(), s.effects.clone(), categories)
            })
            .collect();
        assert_eq!(
            told,
            [
                ("b", vec![Effect::Flag, Effect::Categorize], vec!["Winter"]),
                ("a", vec![Effect::Categorize], vec!["Geld"]),
            ]
        );
    }

    fn label(ids: &[&str]) -> RuleAction {
        RuleAction::Label {
            label_ids: values(ids),
        }
    }

    #[test]
    fn labels_add_up_and_a_missing_one_keeps_the_mail_in_place() {
        let about_bills = |actions| definition(subject("rechnung"), actions);
        let rules = [
            rule("a", about_bills(vec![label(&["travel", "home", "travel"])])),
            rule("gone", about_bills(vec![label(&["home", "weg"])])),
            rule("b", about_bills(vec![label(&["home", "work"])])),
            rule(
                "gone too",
                about_bills(vec![
                    RuleAction::MarkRead,
                    label(&["weg"]),
                    to_folder("bills"),
                ]),
            ),
            rule("c", about_bills(vec![label(&["work"]), RuleAction::Trash])),
        ];
        let mut targets = targets();
        targets.labels.insert("work".into());
        let (mail, known) = (mail(), known(ME));
        let carried = BTreeSet::from(["travel".to_owned()]);
        let facts = Facts {
            message: &mail,
            body: None,
            labels: &carried,
            own_labels: &targets.labels,
            known: &known,
        };
        let sorted = |rules, facts: &Facts| {
            let outcome = evaluate(rules, facts, &targets, Moment::Arrival);
            outcome.unwrap().effective(facts)
        };
        let outcome = sorted(&rules, &facts);
        assert!(outcome.changes());
        assert_eq!((outcome.destination, outcome.read_by), (None, None));
        assert_eq!(outcome.placed_by, Some(&rules[3]));
        let steps = outcome.steps(&facts);
        let told = steps.iter().map(|s| (&*s.rule_id, &*s.effects, &*s.labels));
        assert_eq!(
            told.collect::<Vec<_>>(),
            [
                ("a", &[Effect::Label][..], &["home".to_owned()][..]),
                ("b", &[Effect::Label], &["work".to_owned()]),
            ]
        );

        let only_first = &rules[..1];
        let carried = BTreeSet::from(["travel", "home"].map(str::to_owned));
        let facts = Facts {
            labels: &carried,
            ..facts
        };
        assert!(!sorted(only_first, &facts).changes());
    }

    fn has_label(ids: &[&str]) -> Condition {
        Condition::Label {
            label_ids: values(ids),
        }
    }

    #[test]
    fn a_missing_label_leaves_open_whether_a_condition_holds() {
        let (mail, known) = (mail(), known(ME));
        let carried = BTreeSet::from(["home".to_owned()]);
        let own_labels = ["home", "travel"].map(str::to_owned).into();
        let facts = Facts {
            message: &mail,
            body: None,
            labels: &carried,
            own_labels: &own_labels,
            known: &known,
        };
        let body = || Condition::Body {
            matching: TextMatch::Contains,
            values: values(&["frist"]),
        };
        let (gone, yes, no) = (
            || has_label(&["weg"]),
            || subject("rechnung"),
            || subject("angebot"),
        );
        use GroupMode::{All, Any, None as Nothing};
        for (condition, expected) in [
            (has_label(&["home"]), Ok(true)),
            (has_label(&["travel", "home"]), Ok(true)),
            (has_label(&["travel"]), Ok(false)),
            (group(Nothing, vec![has_label(&["home"])]), Ok(false)),
            (gone(), Err(Missing::Label)),
            (has_label(&["weg", "home"]), Ok(true)),
            (has_label(&["travel", "weg"]), Err(Missing::Label)),
            (group(All, vec![gone(), yes()]), Err(Missing::Label)),
            (group(All, vec![gone(), no()]), Ok(false)),
            (group(Any, vec![gone(), yes()]), Ok(true)),
            (group(Any, vec![gone(), no()]), Err(Missing::Label)),
            (group(Nothing, vec![gone(), yes()]), Ok(false)),
            (group(Nothing, vec![gone(), no()]), Err(Missing::Label)),
            // Der Text kann noch dagegen entscheiden.
            (group(All, vec![gone(), body()]), Err(Missing::Body)),
            (group(All, vec![body(), gone()]), Err(Missing::Body)),
        ] {
            assert_eq!(matches(&condition, &facts), expected, "{condition:?}");
        }
    }

    #[test]
    fn a_rule_that_lost_its_label_keeps_mail_from_later_ones() {
        let unless = |label: &str| {
            group(
                GroupMode::None,
                vec![has_label(&[label]), subject("angebot")],
            )
        };
        let archive = |when| {
            let actions = vec![RuleAction::MarkRead, to_folder("bills")];
            let both = group(GroupMode::All, vec![subject("rechnung"), when]);
            rule("first", definition(both, actions))
        };
        let trash = rule(
            "last",
            definition(subject("rechnung"), vec![RuleAction::Trash]),
        );
        let mail = Message {
            is_read: Some(false),
            ..mail()
        };
        let (labels, known) = (BTreeSet::new(), known(ME));
        // `old` kennt das Label noch: Es ist eben erst verschwunden.
        let (now, mut old) = (targets(), targets());
        old.labels.insert("weg".into());
        let facts = Facts {
            message: &mail,
            body: None,
            labels: &labels,
            own_labels: &now.labels,
            known: &known,
        };
        for (condition, place, targets) in [
            (unless("home"), Some("bills"), &now),
            (unless("weg"), None, &now),
            (unless("weg"), None, &old),
            (has_label(&["home"]), Some("trash"), &now),
            (has_label(&["weg"]), None, &now),
            // Auch wenn es ohne das Label schon feststünde, ist sie angehalten.
            (
                group(
                    GroupMode::Any,
                    vec![has_label(&["weg"]), subject("rechnung")],
                ),
                None,
                &now,
            ),
            (
                group(
                    GroupMode::All,
                    vec![has_label(&["weg"]), subject("angebot")],
                ),
                Some("trash"),
                &now,
            ),
        ] {
            let rules = [archive(condition), trash.clone()];
            let outcome = evaluate(&rules, &facts, targets, Moment::Arrival).unwrap();
            assert_eq!(outcome.destination, place, "{rules:?}");
            assert_eq!(outcome.read_by.is_some(), place == Some("bills"));
        }
        let asks = archive(has_label(&["weg"])).definition.unwrap();
        let gone = texts::folders::label_gone();
        assert_eq!(asks.problem(&now).as_deref(), Some(gone));
        assert_eq!(asks.validate(&now), Err(gone.to_owned()));
        assert_eq!(asks.problem(&old), None);
        let none = definition(has_label(&[]), vec![RuleAction::MarkRead]);
        assert_eq!(
            none.validate_conditions(),
            Err(texts::rules::no_label_chosen().to_owned())
        );
    }

    #[test]
    fn labels_need_to_exist_and_fit_into_one_request() {
        let gives = |actions| definition(subject("rechnung"), actions);
        let gone = texts::folders::label_gone().to_owned();
        let check = |actions| gives(actions).validate(&targets());
        assert_eq!(check(vec![label(&["home", "travel"])]), Ok(()));
        assert!(check(vec![label(&[])]).is_err());
        assert_eq!(check(vec![label(&["home", "weg"])]), Err(gone));
        let many: Vec<String> = (0..=MAX_LABELS).map(|n| format!("l-{n}")).collect();
        let mut targets = targets();
        targets.labels = many.iter().cloned().collect();
        let [all, fits] = [&many[..], &many[1..]].map(|ids| {
            gives(vec![RuleAction::Label {
                label_ids: ids.to_vec(),
            }])
        });
        assert!(all.validate(&targets).is_err());
        assert!(fits.validate(&targets).is_ok());
    }

    #[test]
    fn waiting_rules_apply_only_once_the_time_is_over() {
        let rules = [
            rule("later", waiting(7, true, vec![RuleAction::Trash])),
            rule(
                "now",
                definition(subject("rechnung"), vec![RuleAction::Flag]),
            ),
        ];
        let targets = targets();
        let known = known(ME);
        let received = civil::parse_utc("2026-12-01T08:00:00Z").unwrap();
        let read = Message {
            received_at: Some("2026-12-01T08:00:00Z".into()),
            is_read: Some(true),
            ..mail()
        };
        let arrival = arrive(&rules, &read, &targets);
        assert_eq!(arrival.destination, None);
        assert_eq!(arrival.later, [&rules[0]]);
        assert!(arrival.flagged_by.is_some());

        let destination = |message: &Message, now| {
            let facts = Facts {
                message,
                body: None,
                labels: &BTreeSet::new(),
                own_labels: &HashSet::new(),
                known: &known,
            };
            evaluate(&rules, &facts, &targets, Moment::At(now))
                .unwrap()
                .destination
                .map(str::to_owned)
        };
        let week = 7 * 86_400;
        assert_eq!(destination(&read, received + week - 1), None);
        let trash = Some("trash".to_owned());
        assert_eq!(destination(&read, received + week), trash);
        for keeps in [
            Message {
                is_read: Some(false),
                ..read.clone()
            },
            Message {
                flag_status: Some("flagged".into()),
                ..read.clone()
            },
            Message {
                received_at: None,
                ..read.clone()
            },
        ] {
            assert_eq!(destination(&keeps, received + 2 * week), None);
        }
    }

    #[test]
    fn a_stopping_rule_also_keeps_later_ones_from_waiting() {
        let mut stop = definition(subject("rechnung"), vec![]);
        stop.stop = true;
        let mut rules = [
            rule("stop", stop),
            rule("later", waiting(7, false, vec![RuleAction::Trash])),
        ];
        let targets = targets();
        assert!(arrive(&rules, &mail(), &targets).later.is_empty());
        rules.reverse();
        assert_eq!(arrive(&rules, &mail(), &targets).later.len(), 1);
    }

    #[test]
    fn rejects_incomplete_and_dangerous_definitions() {
        let ok = || subject("rechnung");
        let read = || vec![RuleAction::MarkRead];
        let deep = (0..MAX_DEPTH).fold(ok(), |c, _| group(GroupMode::All, vec![c]));
        assert!(
            definition(deep.clone(), read())
                .validate(&targets())
                .is_ok()
        );
        for bad in [
            definition(subject("  "), read()),
            definition(from(TextMatch::Contains, &[]), read()),
            definition(from(TextMatch::Domain, &["@"]), read()),
            definition(
                Condition::Subject {
                    matching: TextMatch::Domain,
                    values: values(&["a.b"]),
                },
                read(),
            ),
            definition(group(GroupMode::All, vec![]), read()),
            // Nur Ausnahmen, auch versteckt in „mindestens eine“.
            definition(group(GroupMode::None, vec![ok()]), read()),
            definition(
                group(
                    GroupMode::Any,
                    vec![ok(), group(GroupMode::None, vec![ok()])],
                ),
                read(),
            ),
            definition(group(GroupMode::All, vec![deep]), read()),
            definition(ok(), vec![]),
            definition(ok(), vec![RuleAction::Trash, to_folder("bills")]),
            definition(ok(), vec![to_folder("weg")]),
            definition(ok(), vec![to_folder("inbox")]),
            definition(ok(), vec![RuleAction::Archive]),
            definition(ok(), vec![categorize(&[])]),
            definition(ok(), vec![categorize(&["Reise", " "])]),
            definition(ok(), vec![categorize(&["Reise, Hotel"])]),
            definition(
                Condition::Body {
                    matching: TextMatch::Equals,
                    values: values(&["x"]),
                },
                read(),
            ),
            waiting(0, false, read()),
            waiting(MAX_WAIT_DAYS + 1, false, read()),
            Definition {
                stop: true,
                ..waiting(7, false, read())
            },
        ] {
            assert!(bad.validate(&targets()).is_err(), "{bad:?}");
        }
        assert!(waiting(7, true, read()).validate(&targets()).is_ok());
        let categories = definition(ok(), vec![categorize(&["Reise"])]);
        assert!(categories.validate(&targets()).is_ok());
        assert!(validate_name(" ").is_err());
        assert!(validate_name(&"x".repeat(MAX_NAME + 1)).is_err());
        assert!(validate_name("Rechnungen").is_ok());
    }

    #[test]
    fn stored_format_stays_readable() {
        // Dieses JSON liegt so in Datenbanken; ändert es sich, braucht es eine neue Version.
        let json = r#"{"version":1,"when":{"type":"group","mode":"all","items":[
            {"type":"from","matching":"domain","values":["firma.example"]},
            {"type":"to","matching":"equals","values":["a@b.example"]},
            {"type":"subject","matching":"startsWith","values":["Re"]},
            {"type":"attachments","present":true},
            {"type":"importance","level":"high"},
            {"type":"addressed","how":"copy"},
            {"type":"group","mode":"none","items":[{"type":"addressed","how":"unlisted"}]}]},
            "actions":[{"action":"markRead"},{"action":"flag"},{"action":"move","folderId":"f"}],
            "stop":true}"#;
        let parsed = Definition::parse(json).expect("lesbar");
        assert_eq!(parsed.wait, None);
        let newer = r#"{"version":1,"when":{"type":"group","mode":"all","items":[
            {"type":"body","matching":"contains","values":["abmelden"]},
            {"type":"contact","known":false},
            {"type":"sender","kind":"automatic"}]},
            "actions":[{"action":"categorize","categories":["Reise"]},{"action":"archive"}],
            "stop":false,"wait":{"days":7,"onlyRead":true}}"#;
        let newer = Definition::parse(newer).expect("lesbar");
        let again = serde_json::to_string(&newer).unwrap();
        assert_eq!(Definition::parse(&again), Some(newer));
        let again = serde_json::to_string(&parsed).unwrap();
        assert_eq!(Definition::parse(&again), Some(parsed));
        assert_eq!(
            Definition::parse(&json.replace("\"version\":1", "\"version\":2")),
            None
        );
        assert_eq!(Definition::parse(&json.replace("copy", "neu")), None);

        let labels = r#"{"action":"label","labelIds":["Label_1"]}"#;
        assert_eq!(
            serde_json::from_str::<RuleAction>(labels).unwrap(),
            label(&["Label_1"])
        );
        let labels = r#"{"type":"label","labelIds":["Label_1"]}"#;
        assert_eq!(
            serde_json::from_str::<Condition>(labels).unwrap(),
            has_label(&["Label_1"])
        );
    }

    #[test]
    fn problems_speak_the_language_of_the_app() {
        let rule = |actions| Definition {
            version: VERSION,
            when: from(TextMatch::Contains, &["a"]),
            actions,
            stop: false,
            wait: None,
        };
        let halted = |actions, targets: &Targets| rule(actions).problem(targets).unwrap();
        assert_eq!(
            halted(vec![to_folder("old")], &targets()),
            "Der Zielordner liegt in „Papierkorb“."
        );
        assert_eq!(
            halted(vec![RuleAction::Trash], &Targets::default()),
            "Der Ordner „Gelöschte Elemente“ fehlt."
        );

        let _english = in_english();
        assert_eq!(
            halted(vec![to_folder("old")], &targets()),
            "The target folder is in “Papierkorb”."
        );
        assert_eq!(
            halted(vec![RuleAction::Trash], &Targets::default()),
            "The folder “Deleted Items” is missing."
        );
        assert_eq!(
            halted(vec![to_folder("gone")], &targets()),
            "The target folder no longer exists."
        );
        assert_eq!(
            halted(vec![RuleAction::Archive], &targets()),
            "The mailbox has no archive folder."
        );
        let mut waiting = rule(vec![RuleAction::Flag]);
        waiting.wait = Some(Wait {
            days: 0,
            only_read: false,
        });
        assert_eq!(
            waiting.validate(&targets()).unwrap_err(),
            "A rule can wait between 1 and 365 days."
        );
        let mut empty = rule(vec![RuleAction::Flag]);
        empty.when = from(TextMatch::Contains, &[""]);
        assert_eq!(
            empty.validate(&targets()).unwrap_err(),
            "One condition still needs its text."
        );
        assert_eq!(validate_name(" ").unwrap_err(), "The rule needs a name.");
    }
}
