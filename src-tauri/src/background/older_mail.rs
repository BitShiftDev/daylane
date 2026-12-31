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
    /// Wartet, bis ein Abgleich ältere Mails vermisst (`older_mail`), und holt sie dann bis
    /// zum Ende. Ohne Verbindung versucht es das nach `first_pause` von selbst wieder, nach
    /// Serverfehlern in wachsendem Abstand.
    pub(crate) async fn follow_older_mail<F: Future<Output = ()>>(
        &self,
        first_pause: Duration,
        report: impl Fn(MailSync) -> F,
    ) {
        let mut pause = Pause::new(first_pause);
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
                    Ok(Some(section)) => {
                        pause.worked();
                        report(section).await;
                    }
                    Ok(None) => break None,
                    Err(e) => break pause.after(e.kind),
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
