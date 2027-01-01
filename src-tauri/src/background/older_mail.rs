//! Holt ältere Mails nach, wenn ein Anbieter den ersten Abgleich in Abschnitten liefert
//! (`Next::Later`). Bei einem großen Gmail-Postfach dauert das lange.
//!
//! Jeder Abschnitt nimmt sich die Sperre des Abgleichs neu. Dazwischen kommen der Abruf und
//! geöffnete Ordner an die Reihe, und die Oberfläche zeigt, was schon da ist. Auf den
//! Anbieter gewartet wird vor der Sperre.
//!
//! Auf dieselbe Weise läuft vorher der Vergleich des ganzen Postfachs, wenn der Anbieter nicht
//! mehr weiß, was sich seit dem letzten Mal geändert hat (`MailProvider::compare_mailbox`).

use std::sync::Arc;
use std::time::Duration;

use tauri::AppHandle;

use super::emit_for;
use super::mail::{MAIL_SYNCED_EVENT, MailSync, SyncSummary};
use crate::accounts::AccountState;
use crate::db;
use crate::error::{CommandResult, ErrorKind};
use crate::provider::MailProvider;

/// Pause ohne Verbindung und nach dem ersten Serverfehler. Sonst wartete der Rest auf den
/// nächsten Abruf, und der kommt vielleicht erst in einer Stunde.
const FIRST_PAUSE: Duration = Duration::from_secs(60);
/// So oft verdoppelt sich die Pause höchstens, das ist gut eine halbe Stunde.
const MAX_DOUBLINGS: u32 = 5;

/// Wie lange es nach einem Fehler wartet, bis es von selbst wieder anfängt.
struct Pause {
    first: Duration,
    /// Serverfehler, seit zuletzt etwas gelang.
    failures: u32,
}

impl Pause {
    fn new(first: Duration) -> Self {
        Self { first, failures: 0 }
    }

    /// `None`, wenn Warten nicht hilft. Diesen Fehler trifft auch der nächste Abruf; er meldet
    /// ihn, und danach geht es weiter.
    fn after(&mut self, error: ErrorKind) -> Option<Duration> {
        match error {
            ErrorKind::Network => Some(self.first),
            ErrorKind::Unavailable => {
                let pause = self.first * (1 << self.failures.min(MAX_DOUBLINGS));
                self.failures += 1;
                Some(pause)
            }
            _ => None,
        }
    }

    fn worked(&mut self) {
        self.failures = 0;
    }
}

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
    account.follow_older_mail(FIRST_PAUSE, report).await;
}

impl AccountState {
    /// Wartet, bis ein Abgleich ältere Mails vermisst (`older_mail`), vergleicht dann, was zu
    /// vergleichen ist, und holt sie bis zum Ende. Ohne Verbindung versucht es das nach
    /// `first_pause` von selbst wieder, nach Serverfehlern in wachsendem Abstand.
    pub(crate) async fn follow_older_mail<F: Future<Output = ()>>(
        &self,
        first_pause: Duration,
        report: impl Fn(MailSync) -> F,
    ) {
        let mut before_comparing = Pause::new(first_pause);
        let mut before_loading = Pause::new(first_pause);
        let mut wait = None;
        loop {
            tokio::select! {
                () = self.sign_out_signal.raised() => return,
                () = self.older_mail.notified() => {}
                () = tokio::time::sleep(wait.unwrap_or_default()), if wait.is_some() => {}
            }
            let compared = loop {
                match self.next_comparison_section().await {
                    Ok(Some(section)) => {
                        before_comparing.worked();
                        if section.summary.messages_changed > 0 {
                            report(section).await;
                        }
                    }
                    Ok(None) => break None,
                    Err(e) => {
                        let pause = before_comparing.after(e.kind);
                        if pause.is_none() && e.kind != ErrorKind::SignedOut {
                            eprintln!(
                                "Daylane: Vergleich des Postfachs abgebrochen: {}",
                                e.message
                            );
                        }
                        break pause;
                    }
                }
            };
            // Auch wenn der Vergleich nicht weiterkommt: Ältere Mails hängen nicht davon ab.
            let mut turn = Vec::new();
            let loaded = loop {
                match self.next_older_section(&mut turn).await {
                    Ok(Some(section)) => {
                        before_loading.worked();
                        report(section).await;
                    }
                    Ok(None) => break None,
                    Err(e) => break before_loading.after(e.kind),
                }
            };
            wait = compared.into_iter().chain(loaded).min();
        }
    }

    /// Vergleicht den nächsten Abschnitt des Postfachs; `None`, wenn kein Vergleich aussteht.
    pub(crate) async fn next_comparison_section(&self) -> CommandResult<Option<MailSync>> {
        self.sign_out_signal
            .run(async {
                if !db::comparison_is_due(&self.db, self.id()).await? {
                    return Ok(None);
                }
                let client = self.client()?;
                client.ready_for_older_messages().await;
                let _sync = self.sync_lock.lock().await;
                let changes = client.compare_mailbox().await?;
                Ok(changes.map(|changes| MailSync {
                    summary: SyncSummary {
                        folders_changed: 0,
                        messages_changed: changes.changed,
                    },
                    new_in_inbox: None,
                    sorted: 0,
                    is_partial: true,
                    reaches_beyond: true,
                }))
            })
            .await
    }

    /// Holt den nächsten Abschnitt; `None`, wenn nichts mehr fehlt. Ordner und Labels wechseln
    /// sich ab, `turn` sind die übrigen dieser Runde.
    pub(crate) async fn next_older_section(
        &self,
        turn: &mut Vec<String>,
    ) -> CommandResult<Option<MailSync>> {
        loop {
            if turn.is_empty() {
                *turn = db::partly_synced_lists(&self.db, self.id()).await?;
                turn.reverse();
            }
            let Some(list_id) = turn.pop() else {
                return Ok(None);
            };
            let section = self.sign_out_signal.run(async {
                self.client()?.ready_for_older_messages().await;
                self.sync_folder_locked(&list_id).await
            });
            match section.await {
                // Ein Label kann unterdessen gelöscht sein; die übrigen warten nicht darauf.
                Err(_) if !self.has_list(&list_id).await? => {}
                result => return result.map(Some),
            }
        }
    }

    /// Ob es diesen Ordner oder dieses eigene Label gibt.
    pub(super) async fn has_list(&self, id: &str) -> CommandResult<bool> {
        Ok(db::folder_exists(&self.db, self.id(), id).await?
            || db::own_label_exists(&self.db, self.id(), id).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_grow_with_every_server_error() {
        let mut pause = Pause::new(FIRST_PAUSE);
        let minutes = |wait: Option<Duration>| wait.map(|wait| wait.as_secs() / 60);
        for expected in [1, 2, 4, 8, 16, 32, 32] {
            assert_eq!(minutes(pause.after(ErrorKind::Unavailable)), Some(expected));
            // Ob es wieder eine Verbindung gibt, kostet nichts zu fragen.
            assert_eq!(minutes(pause.after(ErrorKind::Network)), Some(1));
        }
        pause.worked();
        assert_eq!(minutes(pause.after(ErrorKind::Unavailable)), Some(1));
        assert_eq!(pause.after(ErrorKind::ReauthRequired), None);
        assert_eq!(pause.after(ErrorKind::Other), None);
    }
}
