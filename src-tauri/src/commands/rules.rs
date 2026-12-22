//! Mail-Regeln verwalten und vor dem Speichern ausprobieren. Sie liegen nur
//! lokal in der verschlüsselten Datenbank und laufen nach jedem Abgleich des
//! Posteingangs (`sync/rules.rs`).

use serde::Serialize;
use tauri::State;

use super::{AppState, CommandError, CommandResult, ErrorKind, INBOX, MessageSummary};
use crate::auth;
use crate::db;
use crate::rules::{Definition, Missing, Moment, Rule, evaluate, validate_name};
use crate::sync::rule_habits;
use crate::sync::rules::{load_known, rule_targets, with_local_body};

/// So viele Treffer zeigt die Vorschau einzeln; gezählt werden alle.
const PREVIEW_LIMIT: usize = 50;
/// So viele Kategorien schlägt der Editor höchstens vor.
const CATEGORY_LIMIT: i64 = 200;
/// Warum eine Regel ruht, die nach Kontakten fragt.
pub(super) const NO_CONTACTS: &str = "Daylane hat deine Kontakte noch nicht geladen.";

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
    CommandError::new(ErrorKind::NotFound, "Die Regel gibt es nicht mehr.")
}

/// Alle Regeln in ihrer Reihenfolge.
#[tauri::command]
pub async fn mail_rules(state: State<'_, AppState>) -> CommandResult<Vec<MailRule>> {
    let session = state.session().await?;
    let account_id = session.account_id();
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
                    (!contacts_ready && definition.asks_for_contacts()).then_some(NO_CONTACTS)
                }),
                None => Some("Diese Regel stammt aus einer neueren Version von Daylane."),
            };
            MailRule {
                problem: problem.map(str::to_owned),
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
    id: Option<String>,
    name: String,
    definition: Definition,
) -> CommandResult<String> {
    let session = state.session().await?;
    let account_id = session.account_id();
    let name = name.trim();
    validate_name(name).map_err(invalid)?;
    definition
        .validate(&rule_targets(&state.db, account_id).await?)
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
pub async fn delete_mail_rule(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    let session = state.session().await?;
    rule_habits::forget_rule(&state.db, session.account_id(), &id).await?;
    db::delete_mail_rule(&state.db, session.account_id(), &id).await?;
    Ok(())
}

/// Schaltet eine Regel ein oder pausiert sie.
#[tauri::command]
pub async fn enable_mail_rule(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> CommandResult<()> {
    let session = state.session().await?;
    if !db::enable_mail_rule(&state.db, session.account_id(), &id, enabled).await? {
        return Err(gone());
    }
    Ok(())
}

/// Bringt die Regeln in die Reihenfolge von `ids`.
#[tauri::command]
pub async fn order_mail_rules(state: State<'_, AppState>, ids: Vec<String>) -> CommandResult<()> {
    let session = state.session().await?;
    db::order_mail_rules(&state.db, session.account_id(), &ids).await?;
    Ok(())
}

/// Zeigt, welche Mails im Posteingang eine Regel träfe, ohne etwas zu ändern.
/// `id` ist die Regel, die gerade bearbeitet wird; nur Regeln davor können ihr
/// zuvorkommen, einer neuen alle.
#[tauri::command]
pub async fn preview_mail_rule(
    state: State<'_, AppState>,
    id: Option<String>,
    definition: Definition,
) -> CommandResult<RulePreview> {
    definition.validate_conditions().map_err(invalid)?;
    let session = state.session().await?;
    let account_id = session.account_id();
    let own_address = db::current_account(&state.db)
        .await?
        .map(|a| a.email)
        .unwrap_or_default();
    let messages = match db::well_known_folder(&state.db, account_id, INBOX).await? {
        Some(inbox) => db::list_messages(&state.db, account_id, &inbox, i64::MAX).await?,
        None => Vec::new(),
    };
    let targets = rule_targets(&state.db, account_id).await?;
    let rules = db::mail_rules(&state.db, account_id).await?;
    let before = rules_before(&rules, id.as_deref());

    let known = load_known(&state.db, account_id, &own_address).await?;
    if known.contacts.is_none() && definition.asks_for_contacts() {
        return Err(invalid(NO_CONTACTS.into()));
    }

    let checked = messages.len();
    let mut matched = 0;
    let mut without_text = 0;
    let mut conn = state.db.acquire().await?;
    let mut hits = Vec::new();
    for message in messages {
        let applies = with_local_body(&mut conn, account_id, &message, &known, |facts| {
            definition.matches(facts)
        })
        .await?;
        match applies {
            Ok(true) => {}
            Ok(false) => continue,
            Err(Missing::Body | Missing::Contacts) => {
                without_text += 1;
                continue;
            }
        }
        matched += 1;
        if hits.len() < PREVIEW_LIMIT {
            let earlier = with_local_body(&mut conn, account_id, &message, &known, |facts| {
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
                message: message.into(),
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

/// Kategorien, die in Mails und Kontakten schon vorkommen, häufigste zuerst.
#[tauri::command]
pub async fn used_categories(state: State<'_, AppState>) -> CommandResult<Vec<String>> {
    let session = state.session().await?;
    Ok(db::used_categories(&state.db, session.account_id(), CATEGORY_LIMIT).await?)
}

fn rules_before<'a>(rules: &'a [Rule], id: Option<&str>) -> &'a [Rule] {
    let end = rules
        .iter()
        .position(|r| Some(r.id.as_str()) == id)
        .unwrap_or(rules.len());
    &rules[..end]
}
