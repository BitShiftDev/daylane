//! Geteilte Postfächer: hinzufügen, die Zustimmung dafür einholen und
//! einstellen, was Daylane darin von selbst tut.
//!
//! Ein geteiltes Postfach läuft über die Anmeldung eines Geschäftskontos und
//! hat nur Mail. Andere sehen jede Änderung darin, deshalb ändert Daylane dort
//! nichts, solange es niemand einschaltet: keine Regeln, kein „gelesen“ beim
//! Öffnen, und es meldet auch nichts.

use std::sync::{Arc, RwLock as StdRwLock};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State};

use super::accounts::{AccountState, FirstSync, run_in_background};
use super::{AppState, CommandError, CommandResult, ErrorKind, browser};
use crate::auth;
use crate::db::{self, MailboxOptions};
use crate::sync::outbox::is_plausible_address;

/// Mindestens so lange wartet der Abruf eines Postfachs, auf das der Zugriff
/// fehlt. Den vergibt jemand von Hand; öfter zu fragen bringt nichts.
pub(super) const NO_ACCESS_WAIT: Duration = Duration::from_secs(15 * 60);

/// Was einen `AccountState` zum geteilten Postfach macht.
pub(super) struct SharedMailbox {
    /// Konto, über das es läuft.
    pub(super) owner_id: String,
    pub(super) address: String,
    options: StdRwLock<MailboxOptions>,
}

impl SharedMailbox {
    pub(super) fn new(owner_id: String, address: String, options: MailboxOptions) -> Self {
        Self {
            owner_id,
            address,
            options: StdRwLock::new(options),
        }
    }

    fn options(&self) -> MailboxOptions {
        *self.options.read().expect("Sperre nicht vergiftet")
    }
}

impl AccountState {
    /// Ob Daylane neue Mails meldet; im eigenen Postfach entscheiden darüber
    /// nur die Einstellungen.
    pub(super) fn notifies(&self) -> bool {
        self.mailbox.as_ref().is_none_or(|m| m.options().notify)
    }

    /// Ob Daylane Regeln anwendet und vorschlägt.
    pub(super) fn applies_rules(&self) -> bool {
        self.mailbox.as_ref().is_none_or(|m| m.options().rules)
    }

    /// Ob es unter „Alle Konten“ steht; ein Konto selbst immer.
    pub(super) fn joins(&self) -> bool {
        self.mailbox.as_ref().is_none_or(|m| m.options().joint)
    }

    /// Geteilte Postfächer gibt es nur in Organisationen. Private
    /// Microsoft-Konten erkennt man an ihrer ID aus 16 Hexadezimalziffern.
    fn can_share(&self) -> bool {
        let id = self.id();
        let private = id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit());
        self.mailbox.is_none() && !private
    }
}

/// Geteiltes Postfach, wie die Oberfläche es sieht.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailboxInfo {
    /// Konto, über das es läuft.
    owner_id: String,
    #[serde(flatten)]
    options: MailboxOptions,
}

/// Angaben zu einem Konto, die geteilte Postfächer betreffen.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sharing {
    /// `None` beim eigenen Postfach.
    mailbox: Option<MailboxInfo>,
    /// Über dieses Konto lassen sich geteilte Postfächer hinzufügen.
    can_share: bool,
}

impl Sharing {
    pub(super) fn of(account: &AccountState) -> Self {
        Self {
            mailbox: account.mailbox.as_ref().map(|m| MailboxInfo {
                owner_id: m.owner_id.clone(),
                options: m.options(),
            }),
            can_share: account.can_share(),
        }
    }
}

fn invalid(message: &str) -> CommandError {
    CommandError::new(ErrorKind::Invalid, message)
}

/// Bleibt gleich, wenn dasselbe Postfach später noch einmal dazukommt; so
/// passt seine Signatur wieder. Die Adresse selbst steht nicht darin, denn die
/// ID steht auch in `settings.json`.
fn mailbox_id(owner_id: &str, address: &str) -> String {
    let digest = Sha256::digest(format!("{owner_id}\n{address}"));
    format!("shared-{}", URL_SAFE_NO_PAD.encode(digest))
}

impl AppState {
    /// Nimmt das Postfach `address` auf, wenn das Konto `owner_id` darauf
    /// zugreifen darf.
    pub(super) async fn add_mailbox(
        &self,
        owner_id: &str,
        address: &str,
    ) -> CommandResult<Arc<AccountState>> {
        let owner = self.person(owner_id)?;
        if !owner.can_share() {
            return Err(invalid(
                "Geteilte Postfächer gibt es nur mit Geschäfts- und Schulkonten.",
            ));
        }
        let address = address.trim().to_lowercase();
        if !is_plausible_address(Some(&address)) {
            return Err(invalid("Das ist keine gültige Mailadresse."));
        }
        if address == db::own_address(&self.db, owner.id()).await?.to_lowercase() {
            return Err(invalid("Das ist die Adresse dieses Kontos selbst."));
        }
        let id = mailbox_id(owner.id(), &address);
        let known = || {
            Err(invalid(
                "Dieses Postfach ist über das Konto schon in Daylane.",
            ))
        };
        if self.accounts.get(&id).is_some() {
            return known();
        }
        owner
            .sign_out_signal
            .run(async { Ok(owner.shared_graph(&address)?.check_access().await?) })
            .await?;

        let _changing = self.accounts.changing.lock().await;
        // Inzwischen kann das Konto abgemeldet oder das Postfach dazugekommen sein.
        let owner = self.person(owner_id)?;
        if self.accounts.get(&id).is_some() {
            return known();
        }
        db::insert_mailbox(&self.db, &id, owner.id(), &address).await?;
        let mailbox = SharedMailbox::new(owner.id().to_owned(), address, MailboxOptions::default());
        let added = Arc::new(AccountState::for_mailbox(id, &owner, mailbox));
        self.accounts.push(added.clone());
        Ok(added)
    }

    pub(super) async fn change_mailbox(
        &self,
        id: &str,
        options: MailboxOptions,
    ) -> CommandResult<()> {
        let account = self.account(id)?;
        let Some(mailbox) = &account.mailbox else {
            return Err(invalid("Das gibt es nur bei geteilten Postfächern."));
        };
        // Nicht mitten in einem Abgleich, der gerade Regeln anwendet.
        let _sync = account.sync_lock.lock().await;
        db::set_mailbox_options(&self.db, account.id(), options).await?;
        *mailbox.options.write().expect("Sperre nicht vergiftet") = options;
        Ok(())
    }
}

/// Öffnet Microsofts Seite für die Zustimmung zu geteilten Postfächern und
/// wartet auf die Rückkehr; `cancel_sign_in` bricht ab.
#[tauri::command]
pub async fn allow_shared_mailboxes(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<()> {
    let account = state.person(&account_id)?;
    let session = account.session()?;
    let email = db::own_address(&state.db, account.id()).await?;
    state
        .in_browser(Some(account.id()), async move {
            let extra = auth::Extra::SharedMailboxes;
            let timeout = auth::SIGN_IN_TIMEOUT;
            session.allow(extra, &email, browser(app), timeout).await
        })
        .await
}

/// Fügt ein geteiltes Postfach über seine Adresse hinzu und gibt seine
/// Konto-ID zurück. Fehlt die Zustimmung noch, schlägt das mit
/// `ConsentRequired` fehl, ohne Zugriff mit `NoAccess`.
#[tauri::command]
pub async fn add_shared_mailbox(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    address: String,
) -> CommandResult<String> {
    let added = state.add_mailbox(&account_id, &address).await?;
    run_in_background(&app, &added, FirstSync::Soon);
    Ok(added.id().to_owned())
}

/// Stellt ein, was Daylane in einem geteilten Postfach von selbst tut.
#[tauri::command]
pub async fn set_mailbox_options(
    state: State<'_, AppState>,
    account_id: String,
    options: MailboxOptions,
) -> CommandResult<()> {
    state.change_mailbox(&account_id, options).await
}
