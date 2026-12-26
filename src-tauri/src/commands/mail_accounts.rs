//! Konten über IMAP: die Server zur Adresse finden, mit Passwort anmelden und
//! das Passwort erneuern. Es geht nur an diese Server und steht danach nur im
//! Schlüsselbund.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State};
use tokio::time::timeout;

use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::accounts::{AccountState, signed_out};
use crate::auth::blocking;
use crate::background::{FirstSync, run_in_background};
use crate::db;
use crate::imap::{Access, ImapError, Server};
use crate::mail_servers::{self, Lookup};
use crate::model::{Account, MailServer, OutgoingServer};
use crate::smtp::{self, SmtpError};
use crate::sync::outbox::is_plausible_address;
use crate::texts;

/// Solange Entwürfe fehlen und Daylane noch nicht mit echten Postfächern erprobt ist,
/// lässt sich in den Paketen kein Konto hinzufügen. Vorhandene laufen dort trotzdem.
pub(super) const MAIL_ACCOUNTS_ALLOWED: bool = cfg!(debug_assertions);

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new(ErrorKind::Invalid, message)
}

/// Bleibt gleich, wenn dasselbe Postfach später noch einmal dazukommt; so passt
/// seine Signatur wieder. Die Adresse selbst steht nicht darin, denn die ID
/// steht auch in `settings.json`.
fn account_id(address: &str, server: &Server) -> String {
    let digest = Sha256::digest(format!("{address}\n{}", server.host()));
    format!("imap-{}", URL_SAFE_NO_PAD.encode(digest))
}

/// Eine Adresse, wie jemand sie eintippt.
fn checked_address(address: &str) -> CommandResult<&str> {
    let address = address.trim();
    if is_plausible_address(Some(address)) {
        Ok(address)
    } else {
        Err(invalid(texts::common::invalid_address(address)))
    }
}

/// So lange darf eine Anmeldung insgesamt dauern; jemand sitzt davor und wartet.
const PATIENCE: Duration = Duration::from_secs(40);

/// Probiert die Anmeldung aus, bevor Daylane sich etwas merkt. `Denied` heißt, dass
/// der Server Name oder Passwort ablehnt; sonst liegt es am Server oder am Weg dorthin.
async fn try_sign_in(access: &Access, password: &str) -> CommandResult<()> {
    let sign_in = access
        .connector
        .sign_in(&access.server, &access.user, password);
    let connection = timeout(PATIENCE, sign_in)
        .await
        .unwrap_or_else(|_| {
            let reason = texts::imap::timed_out();
            Err(ImapError::Unreachable(reason.to_owned()))
        })
        .map_err(|e| {
            let kind = match &e {
                ImapError::Credentials(_) => ErrorKind::Denied,
                _ => ErrorKind::Other,
            };
            CommandError::new(kind, e.to_string())
        })?;
    // Auf den Abschied muss niemand warten.
    tokio::spawn(connection.sign_out());
    Ok(())
}

/// Wie [`try_sign_in`] für den Server zum Senden. Stimmt dort etwas nicht, soll sich das
/// jetzt zeigen und nicht erst mit der ersten Mail.
async fn try_outgoing(access: &Access, password: &str) -> CommandResult<()> {
    let Some(outgoing) = &access.outgoing else {
        return Ok(());
    };
    let sign_in = smtp::sign_in(&access.connector, outgoing, password);
    let connection = timeout(PATIENCE, sign_in)
        .await
        .unwrap_or_else(|_| {
            let reason = texts::imap::timed_out();
            Err(ImapError::Unreachable(reason.to_owned()).into())
        })
        .map_err(|e| match e {
            SmtpError::Credentials(_) => CommandError::new(ErrorKind::Denied, e.to_string()),
            _ => {
                let message = texts::smtp::outgoing_server(&e.to_string());
                CommandError::new(ErrorKind::Other, message)
            }
        })?;
    connection.sign_out();
    Ok(())
}

async fn remember(access: &Access, password: String) -> CommandResult<()> {
    let access = access.clone();
    Ok(blocking(move || access.secrets.save(&access.account_id, &password)).await?)
}

impl AppState {
    /// Nimmt das Postfach auf, wenn beide Server das Passwort annehmen. War es schon
    /// da, gelten ab jetzt der neue Name, das neue Passwort und der neue Server zum
    /// Senden. Gibt den Zustand zurück, wenn es neu dazukam.
    pub(super) async fn add_imap_account(
        &self,
        address: &str,
        name: &str,
        password: String,
        server: &MailServer,
        outgoing: &OutgoingServer,
    ) -> CommandResult<(String, Option<Arc<AccountState>>)> {
        let address = checked_address(address)?.to_lowercase();
        let name = name.replace(char::is_control, " ");
        let name = Some(name.trim()).filter(|name| !name.is_empty());
        let user = server.user.trim();
        if user.is_empty() || password.is_empty() {
            return Err(invalid(texts::imap::incomplete()));
        }
        let host = Server::new(&server.host, server.port).map_err(|e| invalid(e.to_string()))?;
        let id = account_id(&address, &host);
        let server = MailServer {
            host: host.host().to_owned(),
            port: host.port(),
            user: user.to_owned(),
        };
        let sending = Server::new(&outgoing.host, outgoing.port)
            .map_err(|e| invalid(texts::smtp::outgoing_server(&e.to_string())))?;
        let outgoing = OutgoingServer {
            host: sending.host().to_owned(),
            port: sending.port(),
            encryption: outgoing.encryption,
            user: match outgoing.user.trim() {
                "" => user.to_owned(),
                user => user.to_owned(),
            },
        };
        let access = self.mail_access(&id, &server, Some(&outgoing))?;
        try_sign_in(&access, &password).await?;
        try_outgoing(&access, &password).await?;

        let _changing = self.accounts.changing.lock().await;
        remember(&access, password).await?;
        db::upsert_imap_account(&self.db, &id, &address, name, &server, &outgoing).await?;
        if let Some(known) = self.accounts.get(&id) {
            known.imap_session()?.reconnect(access);
            return Ok((id, None));
        }
        let added = Arc::new(AccountState::imap(self.db.clone(), access));
        self.accounts.push(added.clone());
        Ok((id, Some(added)))
    }

    /// Tauscht das Passwort eines IMAP-Kontos aus, wenn der Server das neue annimmt.
    pub(super) async fn renew_imap_password(
        &self,
        id: &str,
        password: String,
    ) -> CommandResult<()> {
        let account = self.person(id)?;
        let access = account.imap_session()?.access();
        if password.is_empty() {
            return Err(invalid(texts::imap::incomplete()));
        }
        account
            .sign_out_signal
            .run(try_sign_in(&access, &password))
            .await?;

        let _changing = self.accounts.changing.lock().await;
        // Inzwischen kann das Konto abgemeldet sein; dann bleibt kein Passwort zurück.
        let session = account.imap_session()?;
        remember(&access, password).await?;
        session.reconnect(access);
        Ok(())
    }

    pub(super) async fn profile(&self, id: &str) -> CommandResult<Account> {
        db::get_account(&self.db, id).await?.ok_or_else(signed_out)
    }
}

/// Sucht die Mailserver zu einer Adresse. Bei Anbietern, die Daylane nicht kennt,
/// fragt es dafür unter der Domain der Adresse nach.
#[tauri::command]
pub async fn find_mail_server(address: String) -> CommandResult<Lookup> {
    Ok(mail_servers::find(checked_address(&address)?).await)
}

/// Fügt ein Konto über IMAP hinzu; sein Abruf im Hintergrund beginnt. `Denied`,
/// wenn ein Server Benutzername oder Passwort ablehnt. `name` steht bei Empfängern
/// als Absender und darf leer sein. Ohne Benutzernamen in `outgoing` gilt der aus `server`.
#[tauri::command]
pub async fn add_mail_account(
    app: AppHandle,
    state: State<'_, AppState>,
    address: String,
    name: String,
    password: String,
    server: MailServer,
    outgoing: OutgoingServer,
) -> CommandResult<Account> {
    if !MAIL_ACCOUNTS_ALLOWED {
        return Err(invalid(texts::provider::unsupported()));
    }
    let (id, added) = state
        .add_imap_account(&address, &name, password, &server, &outgoing)
        .await?;
    if let Some(added) = added {
        // Den ersten Abgleich beginnt die Oberfläche, denn sie zeigt das Konto gleich.
        run_in_background(&app, &added, FirstSync::ByInterface);
    }
    state.profile(&id).await
}

/// Meldet ein IMAP-Konto mit einem neuen Passwort an, etwa weil es der Server
/// nicht mehr annimmt.
#[tauri::command]
pub async fn renew_mail_password(
    state: State<'_, AppState>,
    account_id: String,
    password: String,
) -> CommandResult<()> {
    state.renew_imap_password(&account_id, password).await
}
