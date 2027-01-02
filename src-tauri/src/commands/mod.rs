//! Tauri-Kommandos für die Oberfläche: Sie prüfen Eingaben, reichen sie weiter
//! und formen das Ergebnis. Zustand und Hintergrund stehen in `app_state`,
//! `accounts` und `background`.
//!
//! Die Oberfläche bekommt nur fertige Daten und Fehlerarten, nie Tokens.
//! Welche Kommandos sie aufrufen darf, regelt `capabilities/default.json`.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::accounts::{AccountState, NewLogin, signed_out};
use crate::app_state::AppState;
use crate::auth::{
    self, AuthError, AuthProvider, ConfigError, GoogleGrant, KeyringStore, MicrosoftConfig,
    SignedIn,
};
use crate::background::mail::{MAIL_SYNCED_EVENT, SyncSummary, spawn_outbox, spawn_prefetch};
use crate::background::pending::spawn_pending_changes;
use crate::background::send_later::leave;
use crate::background::{FirstSync, emit_for, run_in_background};
use crate::civil::now_seconds;
use crate::db;
use crate::error::{CommandError, CommandResult, ErrorKind};
use crate::google::account::Login as GoogleLogin;
use crate::model::{
    Account, ComposeKind, DraftContent, MailServer, Message, MessageBody, Recipient,
};
use crate::provider::{Capabilities, ProviderError, ProviderKind};
use crate::senders::looks_like_person;
use crate::sync;
use crate::sync::outbox::{self, is_plausible_address};
use crate::texts;

// ---------- Anmeldung ----------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    /// Angemeldete Konten und geteilte Postfächer in der Reihenfolge, in der
    /// sie dazukamen; leer, wenn abgemeldet.
    accounts: Vec<SignedInAccount>,
    /// Ohne Client-ID ist keine Anmeldung bei Microsoft möglich.
    configured: bool,
    /// Warum die Anmeldung bei Microsoft nicht möglich ist (Konfiguration,
    /// Schlüsselbund).
    problem: Option<String>,
    /// Ohne eigene Einrichtung ist von Google nichts zu sehen.
    google_configured: bool,
    /// Warum die Anmeldung bei Google nicht möglich ist; `None` auch, wenn
    /// niemand sie eingerichtet hat.
    google_problem: Option<String>,
    /// Wo die Konfigurationsdatei erwartet wird.
    config_path: String,
    /// Ein Konto darf eine eigene App-Registrierung mitbringen.
    own_registration_allowed: bool,
    /// Der Tenant, auf den die Einrichtung alle Konten festlegt.
    fixed_tenant: Option<String>,
    /// Wo die bisherige Datenbank jetzt liegt, falls sie sich bei diesem Start
    /// nicht öffnen ließ und Daylane deshalb leer beginnt.
    set_aside: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedInAccount {
    #[serde(flatten)]
    account: Account,
    provider: ProviderKind,
    /// Die App-Registrierung, die jemand für dieses Konto eingetragen hat.
    own_registration: Option<OwnRegistration>,
    /// Nur bei einem IMAP-Konto.
    mail_server: Option<MailServer>,
    /// `None` beim Konto selbst.
    mailbox: Option<MailboxInfo>,
    /// Nur bei einem IMAP-Konto.
    local_calendar: Option<LocalCalendar>,
    capabilities: Capabilities,
}

/// Eigene App-Registrierung für ein einzelnes Konto.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnRegistration {
    client_id: String,
    #[serde(default)]
    tenant: Option<String>,
}

#[tauri::command]
pub async fn auth_status(state: State<'_, AppState>) -> CommandResult<AuthStatus> {
    let mut accounts = Vec::new();
    for account in state.accounts.all() {
        let Some(profile) = db::get_account(&state.db, account.id()).await? else {
            continue;
        };
        // Ein geteiltes Postfach hat keine Anmeldung, also auch keine Registrierung.
        let own = account
            .registration()
            .filter(|registration| registration.own && account.mailbox.is_none());
        accounts.push(SignedInAccount {
            account: profile,
            provider: account.provider(),
            own_registration: own.map(|registration| OwnRegistration {
                client_id: registration.client_id,
                tenant: Some(registration.tenant),
            }),
            mail_server: account.mail_server(),
            mailbox: account.mailbox.as_ref().map(MailboxInfo::from),
            local_calendar: LocalCalendar::of(&account).await?,
            capabilities: account.capabilities(),
        });
    }
    let config = state.microsoft.as_ref().ok();
    let problem = |setup: Option<&ConfigError>| match (setup, &state.store) {
        (Some(e), _) => Some(e.to_string()),
        (None, Err(e)) => Some(texts::auth::keyring_unavailable(e)),
        _ => None,
    };
    Ok(AuthStatus {
        accounts,
        configured: state.microsoft.is_ok(),
        problem: problem(state.microsoft.as_ref().err()),
        google_configured: state.google.is_ok(),
        google_problem: match &state.google {
            Err(ConfigError::GoogleMissing) => None,
            setup => problem(setup.as_ref().err()),
        },
        config_path: state.config_path.display().to_string(),
        own_registration_allowed: config.is_some_and(MicrosoftConfig::allows_own_registration),
        fixed_tenant: config
            .and_then(MicrosoftConfig::fixed_tenant)
            .map(str::to_owned),
        set_aside: state
            .set_aside
            .as_ref()
            .map(|path| path.display().to_string()),
    })
}

/// Öffnet eine Adresse im Systembrowser.
fn browser(app: AppHandle) -> impl FnOnce(&str) -> Result<(), AuthError> {
    move |url| {
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| AuthError::Browser(e.to_string()))
    }
}

impl AppState {
    /// Einrichtung für eine Anmeldung bei Microsoft: eine eingetragene App-Registrierung, bei
    /// einer neuen Anmeldung von `account` dessen eigene, sonst die geltende.
    fn sign_in_config(
        &self,
        account: Option<&AccountState>,
        own: Option<&OwnRegistration>,
    ) -> CommandResult<MicrosoftConfig> {
        let config = self
            .microsoft
            .as_ref()
            .map_err(|e| AuthError::from(e.clone()))?;
        if let Some(own) = own {
            return config
                .with_own_registration(&own.client_id, own.tenant.as_deref())
                .map_err(|e| CommandError::new(ErrorKind::Invalid, e.to_string()));
        }
        Ok(match account.and_then(AccountState::registration) {
            Some(registration) if registration.own => config.for_account(&registration),
            _ => config.clone(),
        })
    }

    /// Meldet im Browser ein weiteres Konto bei `provider` an, mit `known` dieses
    /// Konto neu. Dazu kommt der Zustand, wenn das Konto neu ist.
    async fn sign_in(
        &self,
        known: Option<&str>,
        provider: ProviderKind,
        registration: Option<&OwnRegistration>,
        open: impl FnOnce(&str) -> Result<(), AuthError> + Send + 'static,
    ) -> CommandResult<(Account, Option<Arc<AccountState>>)> {
        let known = known.map(|id| self.person(id)).transpose()?;
        let known = known.as_deref();
        let (account, login) = match known.map_or(provider, AccountState::provider) {
            ProviderKind::Microsoft => {
                let config = self.sign_in_config(known, registration)?;
                let signed_in = self.through_browser(known, config, open).await?;
                (signed_in.account, NewLogin::from(signed_in.session))
            }
            ProviderKind::Google if registration.is_none() => {
                let config = self.google.clone().map_err(AuthError::from)?;
                let signed_in = self.through_browser(known, config, open).await?;
                let grant = GoogleGrant {
                    client_id: signed_in.session.config().client_id.clone(),
                    scopes: signed_in.scopes,
                };
                let login = GoogleLogin::new(signed_in.session, grant);
                (signed_in.account, login.into())
            }
            // Eine eigene App-Registrierung gibt es nur bei Microsoft, und ein
            // IMAP-Konto hat im Browser nichts zu suchen.
            ProviderKind::Google | ProviderKind::Imap => {
                return Err(ProviderError::Unsupported.into());
            }
        };
        let added = self.admit(&account, login).await?;
        Ok((account, added))
    }

    async fn through_browser<P: AuthProvider>(
        &self,
        known: Option<&AccountState>,
        config: P,
        open: impl FnOnce(&str) -> Result<(), AuthError> + Send + 'static,
    ) -> CommandResult<SignedIn<P, KeyringStore>> {
        let expected = match known {
            Some(account) => Some(
                db::get_account(&self.db, account.id())
                    .await?
                    .ok_or_else(signed_out)?,
            ),
            None => None,
        };
        let store = self.keyring()?;
        let http = self.http.clone();
        self.in_browser(known.map(AccountState::id), async move {
            let timeout = auth::SIGN_IN_TIMEOUT;
            auth::sign_in(&config, &http, store, expected.as_ref(), open, timeout).await
        })
        .await
    }
}

/// Öffnet die Anmeldeseite im Systembrowser und wartet auf die Rückkehr. Das
/// Konto kommt zu den vorhandenen dazu, und sein Abruf im Hintergrund beginnt.
/// Mit `account_id` meldet sich dieses Konto neu an; kommt aus dem Browser ein
/// anderes zurück, ändert sich nichts (`OtherAccount`). Bei wem sich ein neues
/// Konto anmeldet, sagt `provider`; ohne Angabe bei Microsoft.
#[tauri::command]
pub async fn sign_in(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: Option<String>,
    registration: Option<OwnRegistration>,
    provider: Option<ProviderKind>,
) -> CommandResult<Account> {
    let provider = provider.unwrap_or(ProviderKind::Microsoft);
    let open = browser(app.clone());
    let (account, added) = state
        .sign_in(account_id.as_deref(), provider, registration.as_ref(), open)
        .await?;
    if let Some(added) = added {
        // Den ersten Abgleich beginnt die Oberfläche, denn sie zeigt das Konto gleich.
        run_in_background(&app, &added, FirstSync::ByInterface);
    }
    Ok(account)
}

#[tauri::command]
pub fn cancel_sign_in(state: State<'_, AppState>) {
    state.stop_browser_round(|_| true);
}

/// Entfernt das Token aus dem Schlüsselbund und alle Daten des Kontos und
/// seiner geteilten Postfächer aus der Datenbank; bei einem geteilten Postfach
/// nur dessen Daten. Seine laufenden Abgleiche bricht es ab, statt auf sie zu warten;
/// andere Konten bleiben, wie sie sind.
#[tauri::command]
pub async fn sign_out(state: State<'_, AppState>, account_id: String) -> CommandResult<()> {
    // Sonst legte eine Zustimmung, die noch kommt, das Token wieder ab.
    state.stop_browser_round(|round| round.account_id.as_ref() == Some(&account_id));
    state.dismiss(&account_id).await
}

// ---------- Mail ----------

/// Höchstzahl der Zeilen, die die Liste eines Ordners bekommt. Die Oberfläche
/// beginnt mit weniger und fragt beim Scrollen nach mehr.
const MAX_FOLDER_MESSAGES: u32 = 200_000;

/// Gleicht die Ordnerliste, den Posteingang und die gesendeten Elemente ab und
/// lädt danach im Hintergrund weitere Texte vorab.
#[tauri::command]
pub async fn sync_mail(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<SyncSummary> {
    let account = state.account(&account_id)?;
    let sync = account.sync_mail_now().await?;
    sync.finish(&app, &account).await;
    spawn_prefetch(account);
    Ok(sync.summary)
}

/// Gleicht die Mails eines Ordners oder eines eigenen Labels ab und meldet die Zahl der
/// Änderungen.
#[tauri::command]
pub async fn sync_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
) -> CommandResult<usize> {
    let account = state.account(&account_id)?;
    let sync = account
        .sign_out_signal
        .run(account.sync_folder_locked(&folder_id))
        .await?;
    if sync.is_partial {
        account.older_mail.notify_one();
    }
    let changed = sync.summary.messages_changed;
    if sync.reaches_beyond {
        // Der Aufrufer liest nur diesen Ordner neu.
        sync.report(&app, &account).await;
        emit_for(&app, &account, MAIL_SYNCED_EVENT, sync.summary);
    } else if sync.sorted > 0 {
        spawn_pending_changes(app, account);
    }
    Ok(changed)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderSummary {
    id: String,
    parent_id: Option<String>,
    name: String,
    /// Standardrolle wie `inbox` oder `sentitems`.
    role: Option<String>,
    unread_count: i64,
    total_count: i64,
    /// Ältere Mails fehlen noch und kommen im Hintergrund nach.
    older_missing: bool,
}

/// Sichtbare Ordner aus der lokalen Datenbank, flach; die Hierarchie ergibt
/// sich aus `parent_id`.
#[tauri::command]
pub async fn mail_folders(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Vec<FolderSummary>> {
    let account = state.account(&account_id)?;
    account.shown_folders().await
}

impl AccountState {
    async fn shown_folders(&self) -> CommandResult<Vec<FolderSummary>> {
        let entries = db::list_folder_entries(&self.db, self.id()).await?;
        let partial = db::partly_synced_lists(&self.db, self.id()).await?;
        Ok(entries
            .into_iter()
            .filter(|e| e.folder.is_hidden != Some(true))
            .map(|e| FolderSummary {
                name: e.shown_name().unwrap_or_default().to_owned(),
                older_missing: partial.contains(&e.folder.id),
                id: e.folder.id,
                parent_id: e.folder.parent_id,
                role: e.well_known_name,
                unread_count: e.folder.unread_count.unwrap_or(0),
                total_count: e.folder.total_count.unwrap_or(0),
            })
            .collect())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageSummary {
    account_id: String,
    id: String,
    folder_id: String,
    conversation_id: Option<String>,
    subject: Option<String>,
    from_name: Option<String>,
    from_address: Option<String>,
    received_at: Option<String>,
    is_read: bool,
    has_attachments: bool,
    is_flagged: bool,
    categories: Vec<String>,
    /// IDs der eigenen Labels dieser Mail; Namen und Farben nennt `mail_labels`.
    labels: Vec<String>,
    /// Nach der Adresse schreibt hier ein Mensch. Von Hand sortierte Absender
    /// (`arrived_state`) gehen vor.
    from_person: bool,
    preview: Option<String>,
}

/// Neueste Mails eines Ordners aus der lokalen Datenbank.
#[tauri::command]
pub async fn folder_messages(
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
    limit: u32,
) -> CommandResult<Vec<MessageSummary>> {
    let account = state.account(&account_id)?;
    let messages = db::list_messages(
        &state.db,
        account.id(),
        &folder_id,
        limit.min(MAX_FOLDER_MESSAGES).into(),
    )
    .await?;
    account.summaries(messages).await
}

impl MessageSummary {
    /// Ohne Labels; die ergänzt [`AccountState::summaries`].
    fn of(account_id: &str, m: Message) -> Self {
        let address = m.from.as_ref().and_then(|f| f.address.as_deref());
        Self {
            account_id: account_id.to_owned(),
            from_person: looks_like_person(address.unwrap_or_default()),
            id: m.id,
            folder_id: m.folder_id,
            conversation_id: m.conversation_id,
            subject: m.subject,
            from_name: m.from.as_ref().and_then(|f| f.name.clone()),
            from_address: m.from.and_then(|f| f.address),
            received_at: m.received_at,
            is_read: m.is_read.unwrap_or(true),
            has_attachments: m.has_attachments.unwrap_or(false),
            is_flagged: m.flag_status.as_deref() == Some("flagged"),
            categories: m.categories.unwrap_or_default(),
            labels: Vec::new(),
            preview: m.body_preview,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSummary {
    /// Neueste Mail der Konversation im Ordner; sie steht für die Zeile.
    latest: MessageSummary,
    /// Mails der Konversation über alle Ordner hinweg, ohne Gelöschte und Junk
    /// (außer man sieht gerade einen dieser Ordner an).
    message_count: i64,
    unread_count: i64,
    has_attachments: bool,
    is_flagged: bool,
    /// IDs der eigenen Labels aller Mails, die `message_count` zählt.
    labels: Vec<String>,
    /// Ordner der Mails, denen Verschieben, Archivieren und Löschen gelten: der gezeigte oder,
    /// in der Ansicht eines Labels, alle, in denen eine Mail der Konversation es trägt.
    folder_ids: Vec<String>,
}

impl ConversationSummary {
    /// Ohne Labels; die ergänzt [`AccountState::conversations`].
    fn of(account_id: &str, e: db::ConversationEntry) -> Self {
        Self {
            latest: MessageSummary::of(account_id, e.latest),
            message_count: e.message_count,
            unread_count: e.unread_count,
            has_attachments: e.has_attachments,
            is_flagged: e.is_flagged,
            labels: Vec::new(),
            folder_ids: e.folder_ids,
        }
    }
}

/// Konversationen mit Mails im Ordner, nach ihrer neuesten Mail dort sortiert.
#[tauri::command]
pub async fn folder_conversations(
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
    limit: u32,
) -> CommandResult<Vec<ConversationSummary>> {
    let account = state.account(&account_id)?;
    let limit = limit.min(MAX_FOLDER_MESSAGES);
    account.conversations(&folder_id, limit).await
}

/// Alle Mails der Konversation einer Mail, älteste zuerst, so wie man sie aus
/// dem Ordner `folder_id` sieht. Nur abgeglichene Ordner tragen dazu bei.
#[tauri::command]
pub async fn conversation_messages(
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
    message_id: String,
) -> CommandResult<Vec<MessageSummary>> {
    let account = state.account(&account_id)?;
    let messages =
        db::conversation_messages(&state.db, account.id(), &folder_id, &message_id).await?;
    if messages.is_empty() {
        return Err(CommandError::new(ErrorKind::NotFound, texts::mail::gone()));
    }
    account.summaries(messages).await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageDetail {
    to_recipients: Vec<Recipient>,
    cc_recipients: Vec<Recipient>,
    /// Unbereinigt; die Oberfläche bereinigt HTML vor der Anzeige.
    body: MessageBody,
}

/// Empfänger und Text einer Mail. Der Text kommt aus der Datenbank oder wird
/// beim Anbieter geholt und gespeichert; offline schlägt das mit `network` fehl.
#[tauri::command]
pub async fn message_detail(
    state: State<'_, AppState>,
    account_id: String,
    message_id: String,
) -> CommandResult<MessageDetail> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let not_found = || CommandError::new(ErrorKind::NotFound, texts::mail::gone());
    let message = db::get_message(&state.db, account_id, &message_id)
        .await?
        .ok_or_else(not_found)?;
    let body = sync::message_body(&state.db, &account.client()?, account_id, &message_id)
        .await?
        .ok_or_else(not_found)?;
    Ok(MessageDetail {
        to_recipients: message.to_recipients.unwrap_or_default(),
        cc_recipients: message.cc_recipients.unwrap_or_default(),
        body,
    })
}

#[cfg(test)]
mod accounts_tests;
mod arrived;
mod attachments;
mod auto_reply;
mod availability;
mod calendar;
mod contacts;
mod drafts;
mod folders;
#[cfg(test)]
mod gmail_actions_tests;
#[cfg(test)]
mod gmail_changes_tests;
#[cfg(test)]
mod gmail_comparison_tests;
#[cfg(test)]
mod gmail_compose_tests;
#[cfg(test)]
mod gmail_content_tests;
#[cfg(test)]
mod gmail_drafts_tests;
#[cfg(test)]
mod gmail_label_actions_tests;
#[cfg(test)]
mod gmail_label_changes_tests;
#[cfg(test)]
mod gmail_label_lists_tests;
#[cfg(test)]
mod gmail_label_rules_tests;
#[cfg(test)]
mod gmail_labels_tests;
#[cfg(test)]
mod gmail_outbox_tests;
#[cfg(test)]
mod gmail_rules_tests;
#[cfg(test)]
mod gmail_search_tests;
#[cfg(test)]
mod gmail_sending_tests;
#[cfg(test)]
mod gmail_tests;
#[cfg(test)]
mod gmail_upload_tests;
#[cfg(test)]
mod google_tests;
mod joint;
#[cfg(test)]
mod joint_tests;
mod labels;
mod local_calendar;
#[cfg(test)]
mod local_calendar_tests;
mod mail_accounts;
#[cfg(test)]
mod mail_accounts_tests;
mod mail_actions;
mod mailboxes;
#[cfg(test)]
mod mailboxes_tests;
mod pending_changes;
mod people;
mod plans;
mod print;
mod recipients;
mod rule_file;
mod rule_habits;
mod rule_jobs;
mod rule_log;
mod rules;
mod search;
mod send_later;
mod settings;

pub use arrived::*;
pub use attachments::*;
pub use auto_reply::*;
pub use availability::*;
pub use calendar::*;
pub use contacts::*;
pub use drafts::*;
pub use folders::*;
pub use joint::*;
pub use labels::*;
pub use local_calendar::*;
pub use mail_accounts::*;
pub use mail_actions::*;
pub use mailboxes::*;
pub use pending_changes::*;
pub use people::*;
pub use plans::*;
pub use print::*;
pub use recipients::*;
pub use rule_file::*;
pub use rule_habits::*;
pub use rule_jobs::*;
pub use rule_log::*;
pub use rules::*;
pub use search::*;
pub use send_later::*;
pub use settings::*;

// ---------- Outbox ----------

/// Eine Mail, wie sie die Oberfläche zum Senden übergibt.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingMail {
    /// Entwurf, aus dem die Mail entstanden ist; seine Anhänge gehen mit.
    #[serde(default)]
    id: Option<String>,
    kind: ComposeKind,
    /// Bezugsmail bei Antworten und Weiterleitungen.
    source_message_id: Option<String>,
    subject: String,
    to: Vec<Recipient>,
    #[serde(default)]
    cc: Vec<Recipient>,
    #[serde(default)]
    bcc: Vec<Recipient>,
    /// HTML aus dem Editor, ohne Zitat; das setzt bei Antworten der Anbieter.
    body_html: String,
    /// Fester Zeitpunkt (UTC, `YYYY-MM-DDTHH:MM:SSZ`); ohne ihn gilt die Bedenkzeit.
    #[serde(default)]
    send_at: Option<String>,
}

impl OutgoingMail {
    fn validate(&self) -> CommandResult<()> {
        let invalid = |message: &str| Err(CommandError::new(ErrorKind::Invalid, message));
        let all = || self.to.iter().chain(&self.cc).chain(&self.bcc);
        if all().next().is_none() {
            return invalid(texts::mail::no_recipient());
        }
        if let Some(bad) = all().find(|r| !is_plausible_address(r.address.as_deref())) {
            return invalid(&texts::common::invalid_address(
                bad.address.as_deref().unwrap_or_default(),
            ));
        }
        match (self.kind, &self.source_message_id) {
            (ComposeKind::New, _) | (_, Some(_)) => Ok(()),
            _ => invalid(texts::mail::no_source()),
        }
    }
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum OutboxItemStatus {
    /// Wartet auf den nächsten Versuch.
    Queued,
    /// Vom Anbieter abgelehnt; wartet auf „Erneut versuchen“ oder „Verwerfen“.
    Failed,
    /// Offen, ob sie hinausging; wartet auf „Erneut senden“, „Als gesendet ablegen“ oder
    /// „Verwerfen“.
    Unclear,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboxItem {
    id: String,
    kind: ComposeKind,
    subject: String,
    to: Vec<Recipient>,
    status: OutboxItemStatus,
    /// Schon gesendet; nur die Kopie in „Gesendet“ fehlt noch.
    accepted: bool,
    attempts: i64,
    last_error: Option<String>,
    /// Sie wartet, weil das Konto sein Sendelimit erreicht hat; weiter geht es um `next_attempt_at`.
    at_send_limit: bool,
    created_at: String,
    next_attempt_at: String,
    /// Entwurf beim Anbieter; er steht dort noch im Entwurfsordner.
    remote_draft_id: Option<String>,
}

impl From<db::OutboxEntry> for OutboxItem {
    fn from(e: db::OutboxEntry) -> Self {
        Self {
            id: e.id,
            kind: e.kind,
            subject: e.content.subject,
            to: e.content.to,
            status: match e.status {
                db::OutboxStatus::Queued | db::OutboxStatus::Draft => OutboxItemStatus::Queued,
                db::OutboxStatus::Failed => OutboxItemStatus::Failed,
                db::OutboxStatus::Unclear => OutboxItemStatus::Unclear,
            },
            accepted: e.accepted,
            attempts: e.attempts,
            last_error: e.last_error,
            at_send_limit: e.at_send_limit && e.attempts > 0,
            created_at: e.created_at,
            next_attempt_at: e.next_attempt_at,
            remote_draft_id: e.remote_draft_id,
        }
    }
}

/// Legt eine Mail in die Outbox. Gesendet wird sie nach der Bedenkzeit aus den
/// Einstellungen oder zu ihrem eigenen Zeitpunkt; bis dahin holt
/// `recall_outbox_item` sie zurück. Ohne Netz bleibt sie in der Outbox und wird
/// mit dem nächsten Abruf erneut versucht.
#[tauri::command]
pub async fn queue_mail(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    mail: OutgoingMail,
) -> CommandResult<OutboxItem> {
    mail.validate()?;
    let send_at = send_time(
        mail.send_at.as_deref(),
        state.settings().mail.send_delay_secs,
        now_seconds(),
    )?;
    let account = state.mailbox_able(&account_id, |c| c.sends)?;
    let account_id = account.id();
    let content = DraftContent {
        subject: mail.subject.trim().to_owned(),
        to: mail.to,
        cc: mail.cc,
        bcc: mail.bcc,
        body_html: mail.body_html,
    };
    let from_draft = match &mail.id {
        Some(id) => {
            db::queue_draft(&state.db, account_id, id, &content, send_at.as_deref()).await?
        }
        None => false,
    };
    let id = match (from_draft, mail.id) {
        (true, Some(id)) => {
            // Als Entwurf geht sie nicht mehr hinaus.
            account.turns.changed(&id);
            id
        }
        // Ohne (noch vorhandenen) Entwurf entsteht die Mail neu.
        _ => {
            let id = auth::pkce::random_token();
            db::insert_outbox(
                &state.db,
                account_id,
                &id,
                mail.kind,
                mail.source_message_id.as_deref(),
                &content,
                send_at.as_deref(),
            )
            .await?;
            id
        }
    };
    let entry = db::get_outbox(&state.db, account_id, &id)
        .await?
        .ok_or_else(|| CommandError::new(ErrorKind::Other, texts::mail::outbox_entry_missing()))?;
    if send_at.is_some() {
        account.outbox_scheduled.notify_one();
    } else {
        spawn_outbox(app, account);
    }
    Ok(entry.into())
}

/// Mails, die noch nicht beim Anbieter angekommen sind, älteste zuerst.
#[tauri::command]
pub async fn outbox_items(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Vec<OutboxItem>> {
    let account = state.account(&account_id)?;
    let entries = db::list_outbox(&state.db, account.id()).await?;
    Ok(entries.into_iter().map(OutboxItem::from).collect())
}

/// Versucht eine wartende oder abgelehnte Mail sofort erneut. Eine mit offenem Ausgang geht
/// damit noch einmal hinaus.
#[tauri::command]
pub async fn retry_outbox_item(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    if !db::requeue_outbox(&state.db, account.id(), &id).await? {
        return Err(CommandError::new(
            ErrorKind::NotFound,
            texts::mail::not_in_outbox(),
        ));
    }
    spawn_outbox(app, account);
    Ok(())
}

/// Eine Mail mit offenem Ausgang gilt als gesendet; sie bekommt nur noch ihre Kopie in
/// „Gesendet“.
#[tauri::command]
pub async fn confirm_outbox_item(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    if !db::confirm_outbox(&state.db, account.id(), &id).await? {
        return Err(CommandError::new(
            ErrorKind::NotFound,
            texts::mail::not_in_outbox(),
        ));
    }
    spawn_outbox(app, account);
    Ok(())
}

/// Nimmt eine Mail oder einen Entwurf aus der Outbox. Der Entwurf beim
/// Anbieter wird gelöscht, solange noch nicht gesendet wurde; offline holt
/// Daylane das nach.
#[tauri::command]
pub async fn discard_outbox_item(
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    state.account(&account_id)?.discard_mail(&id).await
}

impl AccountState {
    async fn discard_mail(&self, id: &str) -> CommandResult<()> {
        let _outbox = self.outbox_lock.lock().await;
        let _turn = self.turns.take(id).await;
        let Some(entry) = db::get_outbox(&self.db, self.id(), id).await? else {
            return Ok(());
        };
        if entry.remote_draft_id.is_none() && entry.draft_attempt.is_none() {
            // Der Anbieter kennt sie nicht; das geht auch ohne Anmeldung.
            db::delete_outbox(&self.db, self.id(), id).await?;
            return Ok(());
        }
        let client = self.client()?;
        let op_id = auth::pkce::random_token();
        outbox::discard(&self.db, &client, self.id(), &entry, &op_id).await?;
        Ok(())
    }
}

/// Beendet die App, auch wenn sie bei geschlossenem Fenster weiterliefe.
#[tauri::command]
pub fn quit(app: AppHandle) {
    leave(app);
}

/// Schemata, die Links aus Mails im Systembrowser bzw. Mailprogramm öffnen dürfen.
const OPENABLE_SCHEMES: &[&str] = &["http", "https", "mailto"];

/// Öffnet einen Link aus einer Mail außerhalb der App. Andere Schemata als
/// http, https und mailto werden abgelehnt, damit eine Mail keine lokalen
/// Dateien oder Programme starten kann.
#[tauri::command]
pub fn open_link(app: AppHandle, url: String) -> CommandResult<()> {
    app.opener()
        .open_url(openable(&url)?.as_str(), None::<&str>)
        .map_err(|e| CommandError::new(ErrorKind::Other, e.to_string()))
}

fn openable(url: &str) -> CommandResult<url::Url> {
    let parsed = url::Url::parse(url)
        .map_err(|_| CommandError::new(ErrorKind::Other, texts::common::invalid_link()))?;
    if !OPENABLE_SCHEMES.contains(&parsed.scheme()) {
        return Err(CommandError::new(
            ErrorKind::Other,
            texts::common::blocked_link(parsed.scheme()),
        ));
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::tests_support::in_english;

    fn mail(kind: ComposeKind, to: &[&str]) -> OutgoingMail {
        OutgoingMail {
            id: None,
            kind,
            source_message_id: None,
            subject: "Hallo".into(),
            to: to
                .iter()
                .map(|a| Recipient {
                    name: None,
                    address: Some((*a).into()),
                })
                .collect(),
            cc: vec![],
            bcc: vec![],
            body_html: String::new(),
            send_at: None,
        }
    }

    #[test]
    fn outgoing_mail_needs_valid_recipients() {
        assert!(
            mail(ComposeKind::New, &["anna@example.org"])
                .validate()
                .is_ok()
        );
        for bad in [
            &[][..],
            &["anna"],
            &["anna@localhost"],
            &["@example.org"],
            &["anna @example.org"],
            &["anna@example."],
            &["a@b@example.org"],
        ] {
            let err = mail(ComposeKind::New, bad).validate().unwrap_err();
            assert_eq!(err.kind, ErrorKind::Invalid, "{bad:?}");
        }
    }

    #[test]
    fn reply_needs_source() {
        let mut reply = mail(ComposeKind::Reply, &["anna@example.org"]);
        assert!(reply.validate().is_err());
        reply.source_message_id = Some("msg-1".into());
        assert!(reply.validate().is_ok());
    }

    #[test]
    fn opens_only_web_and_mail_links() {
        for ok in [
            "https://example.org/plan",
            "http://example.org",
            "mailto:anna@example.org",
        ] {
            assert!(openable(ok).is_ok(), "{ok}");
        }
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "smb://server/share",
            "tauri://localhost",
            "kein link",
        ] {
            assert!(openable(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn errors_speak_english() {
        let _english = in_english();
        let message = |to: &[&str]| mail(ComposeKind::New, to).validate().unwrap_err().message;
        assert_eq!(message(&[]), "The message needs at least one recipient.");
        assert_eq!(message(&["anna"]), "“anna” is not a valid email address.");
        assert_eq!(
            openable("file:///etc/passwd").unwrap_err().message,
            "Links starting with “file:” are not opened"
        );
        assert_eq!(
            CommandError::from(sqlx::Error::PoolClosed).message,
            format!("Database: {}", sqlx::Error::PoolClosed)
        );
        let gone = CommandError::from(crate::sync::folder_ops::FolderError::Missing);
        assert_eq!(gone.message, "This folder no longer exists.");
    }
}
