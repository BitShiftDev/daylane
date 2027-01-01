//! Mail: Abgleich mit Regeln und Vorabladung der Texte, dazu das Senden aus
//! der Outbox.

use std::sync::{Arc, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use tauri::AppHandle;

use super::emit_for;
use super::notifications::notify_new_mail;
use super::pending::spawn_pending_changes;
use crate::accounts::AccountState;
use crate::auth;
use crate::civil::now_seconds;
use crate::db::{self, INBOX, SENT_ITEMS};
use crate::error::{CommandError, CommandResult, ErrorKind};
use crate::model::MailboxChanges;
use crate::provider::MailProvider;
use crate::sync::{self, Reach};
use crate::texts;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSummary {
    pub(crate) folders_changed: usize,
    pub(crate) messages_changed: usize,
}

/// Ergebnis von `sync_mail_now`: was die Oberfläche erfährt, und welche Mails
/// neu im Posteingang liegen (für Benachrichtigungen).
pub(crate) struct MailSync {
    pub(crate) summary: SyncSummary,
    /// Posteingang und die Mails, die seit dem vorigen Abgleich neu dazukamen.
    pub(crate) new_in_inbox: Option<(String, Vec<String>)>,
    /// So viele neue Mails haben die Regeln verändert.
    pub(crate) sorted: usize,
    /// In mindestens einem Ordner oder Label fehlen noch ältere Mails, oder ein Vergleich steht aus.
    pub(crate) is_partial: bool,
    /// Es kann sich auch etwas in anderen Ordnern geändert haben als in den abgeglichenen.
    pub(crate) reaches_beyond: bool,
}

impl MailSync {
    /// Wie [`Self::report`]; ältere Mails, die noch fehlen, kommen gleich danach.
    pub(crate) async fn finish(&self, app: &AppHandle, account: &Arc<AccountState>) {
        self.report(app, account).await;
        if self.is_partial {
            account.older_mail.notify_one();
        }
    }

    /// Meldet neue Mails und schickt, was die Regeln geändert haben.
    pub(crate) async fn report(&self, app: &AppHandle, account: &Arc<AccountState>) {
        if self.sorted > 0 {
            spawn_pending_changes(app.clone(), account.clone());
        }
        if let Some((inbox_id, ids)) = &self.new_in_inbox {
            notify_new_mail(app, account, inbox_id, ids).await;
        }
    }
}

impl AccountState {
    /// Gleicht die Ordnerliste, den Posteingang und die gesendeten Elemente ab.
    /// Die Rollen der Standardordner werden nur neu erfragt, wenn sich Ordner geändert haben
    /// oder noch kein Posteingang bekannt ist.
    pub(crate) async fn sync_mail_now(&self) -> CommandResult<MailSync> {
        self.sign_out_signal.run(self.sync_mail_locked()).await
    }

    async fn sync_mail_locked(&self) -> CommandResult<MailSync> {
        let _sync = self.sync_lock.lock().await;
        let account_id = self.id();
        let client = self.client()?;

        let folders = sync::sync_mail_folders(&self.db, &client, account_id).await?;
        let folders_changed = folders.upserted + folders.removed;
        let mut inbox_id = db::well_known_folder(&self.db, account_id, INBOX).await?;
        if folders_changed > 0 || inbox_id.is_none() {
            sync::sync_folder_roles(&self.db, &client, account_id).await?;
            inbox_id = db::well_known_folder(&self.db, account_id, INBOX).await?;
        }
        // Ohne Gesendete fehlten in Konversationen die eigenen Antworten.
        let sent_id = db::well_known_folder(&self.db, account_id, SENT_ITEMS).await?;
        self.follow_changes(&client).await?;
        let mut messages_changed = 0;
        let mut new_in_inbox = None;
        let mut sorted = 0;
        if let Some(inbox_id) = &inbox_id {
            let (report, inserted) =
                sync::sync_messages_tracking_new(&self.db, &client, account_id, inbox_id).await?;
            messages_changed += report.upserted + report.removed;
            // Vor den Meldungen: Was eine Regel wegräumt oder als gelesen markiert, meldet sich nicht.
            sorted = self.sort_new_mail(&client, inbox_id).await?;
            new_in_inbox = Some((inbox_id.clone(), inserted));
        }
        if let Some(sent_id) = sent_id {
            let report = sync::sync_messages(&self.db, &client, account_id, &sent_id).await?;
            messages_changed += report.upserted + report.removed;
        }

        let sync = MailSync {
            summary: SyncSummary {
                folders_changed,
                messages_changed,
            },
            new_in_inbox,
            sorted,
            is_partial: self.lacks_older_mail().await?,
            reaches_beyond: false,
        };
        Ok(self.with_unreported(sync, inbox_id))
    }

    /// Übernimmt Änderungen am ganzen Postfach, wo der Anbieter sie so meldet.
    async fn follow_changes(&self, provider: &impl MailProvider) -> CommandResult<()> {
        let changes = sync::follow_changes(provider).await?;
        let mut unreported = self.unreported();
        unreported.changed += changes.changed;
        unreported.new_in_inbox.extend(changes.new_in_inbox);
        Ok(())
    }

    fn unreported(&self) -> MutexGuard<'_, MailboxChanges> {
        self.unreported.lock().expect("Sperre nicht vergiftet")
    }

    /// Ergänzt am Ende eines gelungenen Abgleichs, was [`Self::follow_changes`] fand.
    fn with_unreported(&self, mut sync: MailSync, inbox_id: Option<String>) -> MailSync {
        let changes = std::mem::take(&mut *self.unreported());
        sync.reaches_beyond = !changes.is_empty();
        sync.summary.messages_changed += changes.changed;
        if let Some(inbox_id) = inbox_id
            && !changes.new_in_inbox.is_empty()
        {
            let (_, ids) = sync.new_in_inbox.get_or_insert((inbox_id, Vec::new()));
            ids.splice(..0, changes.new_in_inbox);
        }
        sync
    }

    async fn lacks_older_mail(&self) -> sqlx::Result<bool> {
        let lists = db::partly_synced_lists(&self.db, self.id()).await?;
        Ok(!lists.is_empty() || db::comparison_is_due(&self.db, self.id()).await?)
    }

    /// Nach einem Abgleich des Posteingangs: lässt die Regeln über die neuen
    /// Mails laufen und die mit Wartezeit über die, bei denen sie vorbei ist.
    /// Gibt zurück, wie viele sie verändert haben.
    async fn sort_new_mail(
        &self,
        provider: &impl MailProvider,
        inbox_id: &str,
    ) -> CommandResult<usize> {
        if !self.applies_rules() {
            return Ok(0);
        }
        let account_id = self.id();
        db::advance_rules_since(&self.db, account_id, inbox_id).await?;
        db::prune_rule_log(&self.db, account_id).await?;
        let own_address = db::own_address(&self.db, account_id).await?;
        Ok(sync::rules::run_rules(
            &self.db,
            provider,
            account_id,
            &own_address,
            now_seconds(),
            auth::pkce::random_token,
        )
        .await?)
    }

    /// Lädt die nächsten Texte im Posteingang und in den gesendeten Elementen
    /// vorab, nach und nach alle. Läuft schon eine Vorabladung, passiert nichts.
    /// Fehler bleiben folgenlos: Der nächste Abgleich macht weiter, und beim
    /// Öffnen wird nachgeladen.
    pub(crate) async fn prefetch_bodies(&self) {
        // Wer auf das Limit eines Anbieters wartet, hört mit dem Abmelden auf.
        tokio::select! {
            () = self.sign_out_signal.raised() => {}
            () = self.prefetch_next_bodies() => {}
        }
    }

    async fn prefetch_next_bodies(&self) {
        let Ok(mut unreadable) = self.prefetch_lock.try_lock() else {
            return;
        };
        let Ok(client) = self.client() else {
            return;
        };
        let account_id = self.id();
        // Fehlt noch etwas in den Listen, gehört das Limit des Anbieters zuerst ihnen.
        let lists_are_complete = matches!(self.lacks_older_mail().await, Ok(false));
        let reach = if lists_are_complete && client.has_room_for_older_texts().await {
            Reach::All
        } else {
            Reach::Newest
        };
        for (role, limit) in PREFETCH_BODIES {
            let Ok(Some(folder_id)) = db::well_known_folder(&self.db, account_id, role).await
            else {
                continue;
            };
            // Offline schlägt schon der erste Ordner fehl; dann nicht weiter versuchen.
            let loaded = sync::prefetch_bodies(
                &self.db,
                &client,
                account_id,
                &folder_id,
                limit,
                reach,
                &mut unreadable,
            );
            if loaded.await.is_err() {
                return;
            }
        }
    }
}

/// So viele Texte je Ordner kommen nach einem Abruf vorab. Aus den Gesendeten
/// genügen weniger; sie werden vor allem in Konversationen gelesen.
const PREFETCH_BODIES: [(&str, i64); 2] = [(INBOX, 50), (SENT_ITEMS, 20)];

// Alle Ereignisse zu einem Postfach nennen zusätzlich ihr Konto als `accountId`
// (siehe `emit_for`).

/// Ereignis nach jedem Abruf im Hintergrund, mit `SyncSummary`.
pub const MAIL_SYNCED_EVENT: &str = "mail-synced";
/// Ereignis nach einem fehlgeschlagenen Abruf im Hintergrund, mit `CommandError`.
pub const MAIL_SYNC_FAILED_EVENT: &str = "mail-sync-failed";

pub(crate) fn spawn_prefetch(account: Arc<AccountState>) {
    tauri::async_runtime::spawn(async move { account.prefetch_bodies().await });
}

impl AccountState {
    /// Gleicht einen einzelnen Ordner ab oder die Mails eines eigenen Labels.
    pub(crate) async fn sync_folder_locked(&self, folder_id: &str) -> CommandResult<MailSync> {
        let _sync = self.sync_lock.lock().await;
        let account_id = self.id();
        let client = self.client()?;
        if !self.has_list(folder_id).await? {
            return Err(CommandError::new(
                ErrorKind::Other,
                texts::folders::not_found(),
            ));
        }
        if !db::folder_exists(&self.db, account_id, folder_id).await? {
            db::want_label_mail(&self.db, account_id, folder_id).await?;
        }
        self.follow_changes(&client).await?;
        let (report, inserted) =
            sync::sync_messages_tracking_new(&self.db, &client, account_id, folder_id).await?;
        let inbox_id = db::well_known_folder(&self.db, account_id, INBOX).await?;
        let is_inbox = inbox_id.as_deref() == Some(folder_id);
        let has_new = !self.unreported().new_in_inbox.is_empty();
        let sorted = match &inbox_id {
            Some(inbox_id) if is_inbox || has_new => self.sort_new_mail(&client, inbox_id).await?,
            _ => 0,
        };
        let sync = MailSync {
            summary: SyncSummary {
                folders_changed: 0,
                messages_changed: report.upserted + report.removed,
            },
            new_in_inbox: is_inbox.then(|| (folder_id.to_owned(), inserted)),
            sorted,
            is_partial: self.lacks_older_mail().await?,
            reaches_beyond: false,
        };
        Ok(self.with_unreported(sync, inbox_id))
    }
}

// ---------- Outbox ----------

/// Ereignis, wenn sich die Outbox verändert hat (gesendet, verschoben, abgelehnt).
pub const OUTBOX_CHANGED_EVENT: &str = "outbox-changed";

/// So lange wartet ein Abgleich höchstens auf die Outbox.
const OUTBOX_WAIT: Duration = Duration::from_secs(30);

impl AccountState {
    /// Arbeitet die fälligen Mails der Outbox ab.
    pub(crate) async fn process_outbox_now(&self) -> CommandResult<sync::OutboxReport> {
        let _outbox = self.outbox_lock.lock().await;
        Ok(sync::process_outbox(&self.db, &self.client()?, self.id()).await?)
    }
}

/// Arbeitet die Outbox ab und meldet Änderungen der Oberfläche. Fehler der
/// einzelnen Mails stehen in der Outbox; hier bleibt nur die Datenbank übrig.
pub(crate) async fn process_outbox(app: &AppHandle, account: &AccountState) {
    if let Ok(report) = account.process_outbox_now().await
        && report.changed()
    {
        emit_for(app, account, OUTBOX_CHANGED_EVENT, ());
    }
}

/// Wie [`process_outbox`], vor einem Abgleich: Meist bringt er dann gleich mit, was gesendet ist.
/// Eine große Mail ist vielleicht eine Stunde unterwegs; so lange wartet er nicht.
pub(crate) async fn process_outbox_briefly(app: &AppHandle, account: &Arc<AccountState>) {
    if account.outbox_lock.try_lock().is_err() {
        // Sie ist noch vom vorigen Mal unterwegs.
        return;
    }
    let (app, account) = (app.clone(), account.clone());
    let sending = tauri::async_runtime::spawn(async move { process_outbox(&app, &account).await });
    let _ = tokio::time::timeout(OUTBOX_WAIT, sending).await;
}

pub(crate) fn spawn_outbox(app: AppHandle, account: Arc<AccountState>) {
    tauri::async_runtime::spawn(async move { process_outbox(&app, &account).await });
}
