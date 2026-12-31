//! Holt ältere Mails nach, wenn ein Anbieter den ersten Abgleich in Abschnitten liefert
//! (`Next::Later`). Bei einem großen Gmail-Postfach dauert das lange.
//!
//! Jeder Abschnitt nimmt sich die Sperre des Abgleichs neu. Dazwischen kommen der Abruf und
//! geöffnete Ordner an die Reihe, und die Oberfläche zeigt, was schon da ist. Auf den
//! Anbieter gewartet wird vor der Sperre.

use std::sync::Arc;
use std::time::Duration;

use tauri::AppHandle;

use super::emit_for;
use super::mail::{MAIL_SYNCED_EVENT, MailSync};
use crate::accounts::AccountState;
use crate::db;
use crate::error::{CommandResult, ErrorKind};
use crate::provider::MailProvider;

/// Pause ohne Verbindung. Sonst wartete der Rest auf den nächsten Abruf, und der kommt
/// vielleicht erst in einer Stunde.
const OFFLINE_WAIT: Duration = Duration::from_secs(60);

/// Holt ältere Mails nach, bis das Konto abgemeldet wird, und meldet jeden Abschnitt der
/// Oberfläche.
pub(crate) async fn load_older_mail(app: AppHandle, account: Arc<AccountState>) {
    let report = |section: MailSync| {
        let (app, account) = (app.clone(), account.clone());
        async move {
            section.report(&app, &account).await;
            emit_for(&app, &account, MAIL_SYNCED_EVENT, section.summary);
        }
    };
    account.follow_older_mail(OFFLINE_WAIT, report).await;
}

impl AccountState {
    /// Wartet, bis ein Abgleich ältere Mails vermisst (`older_mail`), und holt sie dann bis
    /// zum Ende. Ohne Verbindung versucht es das nach `offline_wait` von selbst wieder. Andere
    /// Fehler trifft auch der nächste Abruf; er meldet sie, und danach geht es weiter.
    pub(crate) async fn follow_older_mail<F: Future<Output = ()>>(
        &self,
        offline_wait: Duration,
        report: impl Fn(MailSync) -> F,
    ) {
        let mut wait = None;
        loop {
            tokio::select! {
                () = self.sign_out_signal.raised() => return,
                () = self.older_mail.notified() => {}
                () = tokio::time::sleep(wait.unwrap_or_default()), if wait.is_some() => {}
            }
            let mut turn = Vec::new();
            wait = loop {
                match self.next_older_section(&mut turn).await {
                    Ok(Some(section)) => report(section).await,
                    Ok(None) => break None,
                    Err(e) if e.kind == ErrorKind::Network => break Some(offline_wait),
                    Err(_) => break None,
                }
            };
        }
    }

    /// Holt den nächsten Abschnitt; `None`, wenn nichts mehr fehlt. Die Ordner wechseln sich
    /// ab, `turn` sind die übrigen dieser Runde.
    pub(crate) async fn next_older_section(
        &self,
        turn: &mut Vec<String>,
    ) -> CommandResult<Option<MailSync>> {
        if turn.is_empty() {
            *turn = db::partly_synced_folders(&self.db, self.id()).await?;
            turn.reverse();
        }
        let Some(folder_id) = turn.pop() else {
            return Ok(None);
        };
        self.sign_out_signal
            .run(async {
                self.client()?.ready_for_older_messages().await;
                self.sync_folder_locked(&folder_id).await.map(Some)
            })
            .await
    }
}
