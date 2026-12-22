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
//! - Zu jeder Änderung lässt sich sagen, welche Regel sie wollte und welche
//!   Bedingungen dafür zutrafen (`Outcome::steps`); das steht im Protokoll.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::model::{Message, Recipient};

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
    Attachments {
        present: bool,
    },
    Importance {
        level: Importance,
    },
    Addressed {
        how: Addressing,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum RuleAction {
    MarkRead,
    Flag,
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
        !matches!(self, RuleAction::MarkRead | RuleAction::Flag)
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
    pub folders: HashSet<String>,
    pub archive: Option<String>,
    pub trash: Option<String>,
    /// Ordner, in die keine empfangenen Mails gehören: Posteingang, Entwürfe, Postausgang.
    pub forbidden: HashSet<String>,
}

impl Targets {
    /// Wohin die Aktion verschiebt; `Err` nennt, was fehlt, `Ok(None)`: bleibt liegen.
    fn destination(&self, action: &RuleAction) -> Result<Option<&str>, &'static str> {
        match action {
            RuleAction::MarkRead | RuleAction::Flag => Ok(None),
            RuleAction::Archive => self
                .archive
                .as_deref()
                .map(Some)
                .ok_or("Das Postfach hat keinen Archivordner."),
            RuleAction::Trash => self
                .trash
                .as_deref()
                .map(Some)
                .ok_or("Der Ordner „Gelöschte Elemente“ fehlt."),
            RuleAction::Move { folder_id } => self
                .folders
                .get(folder_id)
                .map(|id| Some(id.as_str()))
                .ok_or("Den Zielordner gibt es nicht mehr."),
        }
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
            return Err("Die Regel braucht mindestens eine Aktion.".into());
        }
        if self.actions.iter().filter(|a| a.moves()).count() > 1 {
            return Err("Eine Regel kann eine Mail nur an einen Ort verschieben.".into());
        }
        if let Some(problem) = self.problem(targets) {
            return Err(problem.into());
        }
        for action in &self.actions {
            if let RuleAction::Move { folder_id } = action
                && targets.forbidden.contains(folder_id)
            {
                return Err("In diesen Ordner lassen sich keine neuen Mails verschieben.".into());
            }
        }
        Ok(())
    }

    /// Wie `validate`, aber nur die Bedingungen; das genügt für die Vorschau.
    pub fn validate_conditions(&self) -> Result<(), String> {
        if self.version != VERSION {
            return Err("Dieses Format der Regel ist unbekannt.".into());
        }
        let mut tests = 0;
        check(&self.when, 1, &mut tests)?;
        if tests > MAX_TESTS {
            return Err("Die Regel hat zu viele Bedingungen.".into());
        }
        if !has_positive(&self.when) {
            // Nur Ausnahmen träfen fast jede Mail.
            return Err("Die Regel braucht mindestens eine Bedingung.".into());
        }
        Ok(())
    }

    /// Warum die Regel gerade nicht arbeiten kann, etwa ohne ihren Zielordner.
    pub fn problem(&self, targets: &Targets) -> Option<&'static str> {
        self.actions
            .iter()
            .find_map(|a| targets.destination(a).err())
    }

    pub fn matches(&self, message: &Message, own_address: &str) -> bool {
        matches(&self.when, message, own_address)
    }

    pub fn moves(&self) -> bool {
        self.actions.iter().any(RuleAction::moves)
    }
}

pub fn validate_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Die Regel braucht einen Namen.".into());
    }
    if name.trim().chars().count() > MAX_NAME {
        return Err(format!(
            "Der Name darf höchstens {MAX_NAME} Zeichen lang sein."
        ));
    }
    Ok(())
}

fn check(condition: &Condition, depth: usize, tests: &mut usize) -> Result<(), String> {
    let (matching, values, address) = match condition {
        Condition::Group { items, .. } => {
            if depth > MAX_DEPTH {
                return Err("Die Bedingungen sind zu tief verschachtelt.".into());
            }
            if items.is_empty() {
                return Err("Eine Gruppe von Bedingungen ist leer.".into());
            }
            return items.iter().try_for_each(|c| check(c, depth + 1, tests));
        }
        Condition::From { matching, values } | Condition::To { matching, values } => {
            (*matching, values, true)
        }
        Condition::Subject { matching, values } => (*matching, values, false),
        Condition::Attachments { .. }
        | Condition::Importance { .. }
        | Condition::Addressed { .. } => {
            *tests += 1;
            return Ok(());
        }
    };
    *tests += values.len();
    if values.is_empty() || values.iter().any(|v| needle(v, matching).is_empty()) {
        // Ein leerer Text steckt in jeder Mail.
        return Err("Bei einer Bedingung fehlt der Text.".into());
    }
    if values.iter().any(|v| v.chars().count() > MAX_VALUE) {
        return Err(format!(
            "Ein Text darf höchstens {MAX_VALUE} Zeichen lang sein."
        ));
    }
    if matching == TextMatch::Domain && !address {
        return Err("Eine Domain gibt es nur bei Absendern und Empfängern.".into());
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

fn matches(condition: &Condition, message: &Message, own: &str) -> bool {
    match condition {
        Condition::Group { mode, items } => {
            let mut results = items.iter().map(|c| matches(c, message, own));
            match mode {
                GroupMode::All => results.all(|r| r),
                GroupMode::Any => results.any(|r| r),
                GroupMode::None => !results.any(|r| r),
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
            let listed = |list: &Option<Vec<Recipient>>| {
                list.iter()
                    .flatten()
                    .filter_map(|r| r.address.as_deref())
                    .any(|a| normalize(a) == normalize(own))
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
    }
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
/// mehreren Texten nur mit den passenden.
fn reasons(condition: &Condition, message: &Message, own: &str) -> Vec<Condition> {
    if !matches(condition, message, own) {
        return Vec::new();
    }
    let hits = |values: &[String], single: &dyn Fn(Vec<String>) -> Condition| {
        let hit = |v: &&String| matches(&single(vec![(*v).clone()]), message, own);
        single(values.iter().filter(hit).cloned().collect())
    };
    let reason = match condition {
        Condition::Group {
            mode: GroupMode::None,
            ..
        } => return Vec::new(),
        Condition::Group { items, .. } => {
            return items
                .iter()
                .flat_map(|c| reasons(c, message, own))
                .collect();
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
    /// Bedingungen, die dafür zutrafen.
    pub because: Vec<Condition>,
}

/// Was mit einer Mail geschehen soll, nachdem alle Regeln sie gesehen haben.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome<'a> {
    /// Erste Regel, die sie als gelesen markiert.
    pub read_by: Option<&'a Rule>,
    /// Erste Regel, die sie kennzeichnet.
    pub flagged_by: Option<&'a Rule>,
    /// Zielordner; `None`: Die Mail bleibt im Posteingang.
    pub destination: Option<&'a str>,
    /// Regel, die über den Ort entschieden hat, auch wenn ihr Ziel fehlt.
    pub placed_by: Option<&'a Rule>,
    /// Regel, nach der keine weitere mehr galt.
    pub stopped_by: Option<&'a Rule>,
}

impl<'a> Outcome<'a> {
    /// Ohne das, was an der Mail schon so ist.
    pub fn effective(mut self, message: &Message) -> Self {
        if message.is_read.unwrap_or(true) {
            self.read_by = None;
        }
        if message.flag_status.as_deref() == Some("flagged") {
            self.flagged_by = None;
        }
        self.destination = self.destination.filter(|&d| d != message.folder_id);
        self
    }

    /// Ändert sich etwas?
    pub fn changes(&self) -> bool {
        self.read_by.is_some() || self.flagged_by.is_some() || self.destination.is_some()
    }

    /// Welche Regel was tut und warum.
    pub fn steps(&self, message: &Message, own_address: &str) -> Vec<Step> {
        let mut steps: Vec<Step> = Vec::new();
        for (rule, effect) in [
            (
                self.placed_by.filter(|_| self.destination.is_some()),
                Effect::Move,
            ),
            (self.read_by, Effect::Read),
            (self.flagged_by, Effect::Flag),
        ] {
            let Some(rule) = rule else { continue };
            if let Some(step) = steps.iter_mut().find(|s| s.rule_id == rule.id) {
                step.effects.push(effect);
                continue;
            }
            steps.push(Step {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                effects: vec![effect],
                because: rule
                    .definition
                    .as_ref()
                    .map(|d| reasons(&d.when, message, own_address))
                    .unwrap_or_default(),
            });
        }
        steps
    }
}

/// Wertet `rules` in ihrer Reihenfolge für eine Mail aus. Pausierte Regeln
/// zählen nicht.
pub fn evaluate<'a>(
    rules: &'a [Rule],
    message: &Message,
    own_address: &str,
    targets: &'a Targets,
) -> Outcome<'a> {
    let mut outcome = Outcome::default();
    for rule in rules.iter().filter(|r| r.enabled) {
        let Some(definition) = &rule.definition else {
            continue;
        };
        if !definition.matches(message, own_address) {
            continue;
        }
        let halted = definition.problem(targets).is_some();
        if outcome.placed_by.is_none() && definition.moves() {
            outcome.placed_by = Some(rule);
            outcome.destination = definition
                .actions
                .iter()
                .find_map(|a| targets.destination(a).ok().flatten());
        }
        if !halted {
            let wants = |action| definition.actions.contains(&action).then_some(rule);
            outcome.read_by = outcome.read_by.or(wants(RuleAction::MarkRead));
            outcome.flagged_by = outcome.flagged_by.or(wants(RuleAction::Flag));
        }
        if definition.stop {
            outcome.stopped_by = Some(rule);
            break;
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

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
            archive: None,
            trash: Some("trash".into()),
            forbidden: ["inbox", "drafts"].map(String::from).into(),
        }
    }

    #[track_caller]
    fn check_match(condition: Condition, expected: bool) {
        assert_eq!(matches(&condition, &mail(), ME), expected, "{condition:?}");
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
        assert!(matches(&high, &urgent, ME));
    }

    #[test]
    fn addressing_tells_direct_copy_and_unlisted_apart() {
        let how = |own: &str| {
            [Addressing::Direct, Addressing::Copy, Addressing::Unlisted]
                .into_iter()
                .filter(|&how| matches(&Condition::Addressed { how }, &mail(), own))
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
        let outcome = evaluate(&rules, &mail(), ME, &targets);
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
        let steps = evaluate(&rules, &unread, ME, &targets)
            .effective(&unread)
            .steps(&unread, ME);
        assert_eq!(
            steps,
            [
                Step {
                    rule_id: "bills".into(),
                    rule_name: "bills".into(),
                    effects: vec![Effect::Move, Effect::Read],
                    because: vec![from(TextMatch::Contains, &["buchhaltung"])],
                },
                Step {
                    rule_id: "flag".into(),
                    rule_name: "flag".into(),
                    effects: vec![Effect::Flag],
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
        let outcome = evaluate(&rules, &settled, ME, &targets).effective(&settled);
        assert!(!outcome.changes());
        assert!(outcome.steps(&settled, ME).is_empty());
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
        assert_eq!(evaluate(&rules, &mail(), ME, &targets).destination, None);
        rules[0].enabled = false;
        assert_eq!(
            evaluate(&rules, &mail(), ME, &targets).destination,
            Some("trash")
        );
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
        let outcome = evaluate(&rules, &mail(), ME, &targets);
        assert_eq!(outcome.destination, None);
        assert_eq!(
            outcome.read_by, None,
            "eine angehaltene Regel tut gar nichts"
        );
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
        ] {
            assert!(bad.validate(&targets()).is_err(), "{bad:?}");
        }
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
        let again = serde_json::to_string(&parsed).unwrap();
        assert_eq!(Definition::parse(&again), Some(parsed));
        assert_eq!(
            Definition::parse(&json.replace("\"version\":1", "\"version\":2")),
            None
        );
        assert_eq!(Definition::parse(&json.replace("copy", "neu")), None);
    }
}
