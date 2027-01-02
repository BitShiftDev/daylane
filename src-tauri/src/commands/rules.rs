//! Mail-Regeln verwalten und vor dem Speichern ausprobieren. Sie liegen nur
//! lokal in der verschlüsselten Datenbank und laufen nach jedem Abgleich des
//! Posteingangs (`sync/rules.rs`).

use serde::Serialize;
use tauri::State;

use super::{AccountState, AppState, CommandError, CommandResult, ErrorKind, MessageSummary};
use crate::auth;
use crate::db::{self, INBOX};
use crate::provider::Capabilities;
use crate::rules::{Definition, Missing, Moment, Rule, evaluate, validate_name};
use crate::sync::rule_habits;
use crate::sync::rules::{MailLabels, load_known, rule_targets, with_local_body};
use crate::texts;

/// So viele Treffer zeigt die Vorschau einzeln; gezählt werden alle.
const PREVIEW_LIMIT: usize = 50;
/// So viele Kategorien schlägt der Editor höchstens vor.
const CATEGORY_LIMIT: i64 = 200;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailRule {
    id: String,
    name: String,
    enabled: bool,
    /// `None`, wenn diese Version die Regel nicht lesen kann.
    definition: Option<Definition>,
    /// Warum die Regel gerade nichts tut, etwa weil ihr Zielordner fehlt.
    problem: Option<String>,
}

/// Eine vorhandene Mail, auf die die Bedingungen zutreffen.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleHit {
    message: MessageSummary,
    /// Name der früheren Regel, die dieser hier zuvorkommt.
    preempted_by: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RulePreview {
    /// Mails im Posteingang, die geprüft wurden.
    checked: usize,
    matched: usize,
    /// Mails, bei denen der Text entscheidet, der noch nicht geladen ist.
    without_text: usize,
    /// Die neuesten Treffer.
    hits: Vec<RuleHit>,
}

fn invalid(message: String) -> CommandError {
    CommandError::new(ErrorKind::Invalid, message)
}

fn gone() -> CommandError {
    CommandError::new(ErrorKind::NotFound, texts::rules::gone())
}

/// Warum das Konto nicht kann, was die Regel tut oder fragt: Nicht jeder Anbieter
/// kennt Kategorien, Labels, Kontakte oder eigene Ordner.
pub(super) fn supported(definition: &Definition, account: Capabilities) -> Result<(), String> {
    if definition.categorizes() && !account.categories {
        return Err(texts::rules::no_categories().into());
    }
    if definition.uses_labels() && !account.labels {
        return Err(texts::rules::no_labels().into());
    }
    // Bei anderen Anbietern ruht sie nur, solange Daylane keine Kontakte hat.
    if account.labels && !account.contacts && definition.asks_for_contacts() {
        return Err(texts::rules::contacts_unsupported().into());
    }
    if account.labels && definition.moves_to_folder() {
        return Err(texts::rules::no_folders().into());
    }
    Ok(())
}

/// Alle Regeln in ihrer Reihenfolge.
#[tauri::command]
pub async fn mail_rules(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Vec<MailRule>> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let targets = rule_targets(&state.db, account_id).await?;
    let contacts_ready = db::contact_addresses(&state.db, account_id)
        .await?
        .is_some();
    Ok(db::mail_rules(&state.db, account_id)
        .await?
        .into_iter()
        .map(|rule| {
            let problem = match &rule.definition {
                Some(definition) => definition.problem(&targets).or_else(|| {
                    (!contacts_ready && definition.asks_for_contacts())
                        .then(|| texts::rules::no_contacts().to_owned())
                }),
                None => Some(texts::rules::newer_version().to_owned()),
            };
            MailRule {
                problem,
                id: rule.id,
                name: rule.name,
                enabled: rule.enabled,
                definition: rule.definition,
            }
        })
        .collect())
}

/// Speichert eine Regel und gibt ihre ID zurück. Ohne `id` entsteht eine neue
/// am Ende der Reihenfolge.
#[tauri::command]
pub async fn save_mail_rule(
    state: State<'_, AppState>,
    account_id: String,
    id: Option<String>,
    name: String,
    definition: Definition,
) -> CommandResult<String> {
    let account = state.mailbox_able(&account_id, |c| c.rules)?;
    let account_id = account.id();
    let name = name.trim();
    validate_name(name).map_err(invalid)?;
    let targets = rule_targets(&state.db, account_id).await?;
    supported(&definition, account.capabilities())
        .and_then(|()| definition.validate(&targets))
        .map_err(invalid)?;
    match id {
        Some(id) => {
            if !db::update_mail_rule(&state.db, account_id, &id, name, &definition).await? {
                return Err(gone());
            }
            Ok(id)
        }
        None => {
            let id = auth::pkce::random_token();
            db::insert_mail_rule(&state.db, account_id, &id, name, &definition).await?;
            Ok(id)
        }
    }
}

#[tauri::command]
pub async fn delete_mail_rule(
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    rule_habits::forget_rule(&state.db, account.id(), &id).await?;
    db::delete_mail_rule(&state.db, account.id(), &id).await?;
    Ok(())
}

/// Schaltet eine Regel ein oder pausiert sie.
#[tauri::command]
pub async fn enable_mail_rule(
    state: State<'_, AppState>,
    account_id: String,
    id: String,
    enabled: bool,
) -> CommandResult<()> {
    let account = state.mailbox_able(&account_id, |c| c.rules)?;
    if !db::enable_mail_rule(&state.db, account.id(), &id, enabled).await? {
        return Err(gone());
    }
    Ok(())
}

/// Bringt die Regeln in die Reihenfolge von `ids`.
#[tauri::command]
pub async fn order_mail_rules(
    state: State<'_, AppState>,
    account_id: String,
    ids: Vec<String>,
) -> CommandResult<()> {
    let account = state.mailbox_able(&account_id, |c| c.rules)?;
    db::order_mail_rules(&state.db, account.id(), &ids).await?;
    Ok(())
}

/// Zeigt, welche Mails im Posteingang eine Regel träfe, ohne etwas zu ändern.
/// `id` ist die Regel, die gerade bearbeitet wird; nur Regeln davor können ihr
/// zuvorkommen, einer neuen alle.
#[tauri::command]
pub async fn preview_mail_rule(
    state: State<'_, AppState>,
    account_id: String,
    id: Option<String>,
    definition: Definition,
) -> CommandResult<RulePreview> {
    state
        .account(&account_id)?
        .preview_rule(id.as_deref(), &definition)
        .await
}

impl AccountState {
    pub(super) async fn preview_rule(
        &self,
        id: Option<&str>,
        definition: &Definition,
    ) -> CommandResult<RulePreview> {
        definition.validate_conditions().map_err(invalid)?;
        let (db, account_id) = (&self.db, self.id());
        if definition.uses_labels() && !self.capabilities().labels {
            return Err(invalid(texts::rules::no_labels().into()));
        }
        let own_address = db::own_address(db, account_id).await?;
        let messages = match db::well_known_folder(db, account_id, INBOX).await? {
            Some(inbox) => db::list_messages(db, account_id, &inbox, i64::MAX).await?,
            None => Vec::new(),
        };
        let targets = rule_targets(db, account_id).await?;
        let rules = db::mail_rules(db, account_id).await?;
        let before = rules_before(&rules, id);

        let known = load_known(db, account_id, &own_address).await?;
        if known.contacts.is_none() && definition.asks_for_contacts() {
            return Err(invalid(texts::rules::no_contacts().into()));
        }

        let checked = messages.len();
        let mut matched = 0;
        let mut without_text = 0;
        let mut conn = db.acquire().await?;
        let mut hits = Vec::new();
        let ids: Vec<&str> = messages.iter().map(|m| m.id.as_str()).collect();
        let labels =
            MailLabels::load(&mut conn, account_id, &ids, before, Some(definition)).await?;
        if !labels.has_asked(definition) {
            return Err(invalid(texts::folders::label_gone().into()));
        }
        for message in messages {
            let applies =
                with_local_body(&mut conn, account_id, &message, &labels, &known, |facts| {
                    definition.matches(facts)
                })
                .await?;
            match applies {
                Ok(true) => {}
                Ok(false) | Err(Missing::Label) => continue,
                Err(Missing::Body | Missing::Contacts) => {
                    without_text += 1;
                    continue;
                }
            }
            matched += 1;
            if hits.len() < PREVIEW_LIMIT {
                let earlier =
                    with_local_body(&mut conn, account_id, &message, &labels, &known, |facts| {
                        evaluate(before, facts, &targets, Moment::Arrival)
                    })
                    .await?;
                let preempted_by = earlier.ok().and_then(|earlier| {
                    earlier
                        .stopped_by
                        .or(earlier.placed_by.filter(|_| definition.moves()))
                        .map(|r| r.name.clone())
                });
                hits.push(RuleHit {
                    message: MessageSummary::of(account_id, message),
                    preempted_by,
                });
            }
        }
        Ok(RulePreview {
            checked,
            matched,
            without_text,
            hits,
        })
    }
}

/// Kategorien, die in Mails und Kontakten schon vorkommen, häufigste zuerst.
#[tauri::command]
pub async fn used_categories(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Vec<String>> {
    let account = state.account(&account_id)?;
    Ok(db::used_categories(&state.db, account.id(), CATEGORY_LIMIT).await?)
}

fn rules_before<'a>(rules: &'a [Rule], id: Option<&str>) -> &'a [Rule] {
    let end = rules
        .iter()
        .position(|r| Some(r.id.as_str()) == id)
        .unwrap_or(rules.len());
    &rules[..end]
}
