//! Abmelden wartet nicht auf laufende Abgleiche: Es bricht sie ab. Ebenso beendet eine neue Suche
//! die vorige.

use std::future::Future;

use tokio::sync::watch;

use crate::error::{CommandError, CommandResult, ErrorKind};
use crate::texts;

/// Ob ein Konto abgemeldet ist oder es gerade wird. Wer im Hintergrund länger mit dem Anbieter
/// spricht, tut das mit `run` und gibt seine Sperren dann sofort frei.
pub(crate) struct SignOutSignal(watch::Sender<bool>);

impl SignOutSignal {
    pub(crate) fn new() -> Self {
        Self(watch::Sender::new(false))
    }

    /// Führt `work` aus, bis jemand abmeldet; dann endet es mit `SignedOut`.
    /// Offene Transaktionen werden zurückgerollt, laufende Anfragen beendet.
    pub(crate) async fn run<T>(
        &self,
        work: impl Future<Output = CommandResult<T>>,
    ) -> CommandResult<T> {
        tokio::select! {
            biased;
            () = self.raised() => {
                Err(CommandError::new(ErrorKind::SignedOut, texts::auth::signed_out_meanwhile()))
            }
            result = work => result,
        }
    }

    /// Bricht alles ab, was mit `run` läuft oder noch beginnt. Das bleibt so;
    /// nach einer neuen Anmeldung hat das Konto ein neues Signal.
    pub(crate) fn raise(&self) {
        self.0.send_replace(true);
    }

    pub(crate) fn is_raised(&self) -> bool {
        *self.0.borrow()
    }

    /// Wartet, bis jemand abmeldet.
    pub(crate) async fn raised(&self) {
        // Der Sender lebt so lange wie `self`, deshalb kommt hier kein Fehler.
        let _ = self.0.subscribe().wait_for(|raised| *raised).await;
    }
}

/// Die jüngste Suche eines Kontos. Beim Tippen folgt eine auf die andere, und nur die letzte
/// Antwort zählt noch.
#[derive(Default)]
pub(crate) struct LatestSearch(watch::Sender<u64>);

impl LatestSearch {
    /// Beendet die vorige und führt `work` aus, bis die nächste beginnt; dann endet es mit
    /// `Cancelled`.
    pub(crate) async fn run<T>(
        &self,
        work: impl Future<Output = CommandResult<T>>,
    ) -> CommandResult<T> {
        let mut number = 0;
        self.0.send_modify(|latest| {
            *latest += 1;
            number = *latest;
        });
        let mut latest = self.0.subscribe();
        tokio::select! {
            biased;
            _ = latest.wait_for(|latest| *latest != number) => {
                Err(CommandError::new(ErrorKind::Cancelled, texts::mail::search_replaced()))
            }
            result = work => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use tokio::sync::Mutex;

    use super::*;

    #[tokio::test]
    async fn signing_out_frees_the_lock_of_a_long_sync() {
        let signal = Arc::new(SignOutSignal::new());
        let lock = Arc::new(Mutex::new(()));
        let sync = |signal: Arc<SignOutSignal>, lock: Arc<Mutex<()>>| async move {
            signal
                .run(async {
                    let _held = lock.lock().await;
                    std::future::pending::<CommandResult<()>>().await
                })
                .await
        };
        let running = tokio::spawn(sync(signal.clone(), lock.clone()));
        let waiting = tokio::spawn(sync(signal.clone(), lock.clone()));
        while lock.try_lock().is_ok() {
            tokio::task::yield_now().await;
        }

        assert!(!signal.is_raised());
        signal.raise();
        signal.raised().await;
        let held = tokio::time::timeout(Duration::from_secs(5), lock.lock())
            .await
            .expect("Abmelden wartet auf den Abgleich");
        // Auch was währenddessen beginnt, hält das Abmelden nicht auf.
        let late = sync(signal.clone(), lock.clone()).await;
        for result in [running.await.unwrap(), waiting.await.unwrap(), late] {
            assert_eq!(result.unwrap_err().kind, ErrorKind::SignedOut);
        }
        drop(held);
        assert!(signal.is_raised());
    }
}
