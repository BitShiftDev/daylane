//! Abmelden wartet nicht auf laufende Abgleiche: Es bricht sie ab.

use std::future::Future;

use tokio::sync::watch;

use super::{CommandError, CommandResult, ErrorKind};

/// Ob gerade abgemeldet wird. Wer im Hintergrund länger mit dem Anbieter
/// spricht, tut das mit `run` und gibt seine Sperren dann sofort frei.
pub(super) struct SignOutSignal(watch::Sender<bool>);

impl SignOutSignal {
    pub(super) fn new() -> Self {
        Self(watch::Sender::new(false))
    }

    /// Führt `work` aus, bis jemand abmeldet; dann endet es mit `SignedOut`.
    /// Offene Transaktionen werden zurückgerollt, laufende Anfragen beendet.
    pub(super) async fn run<T>(
        &self,
        work: impl Future<Output = CommandResult<T>>,
    ) -> CommandResult<T> {
        let mut signing_out = self.0.subscribe();
        tokio::select! {
            biased;
            _ = signing_out.wait_for(|raised| *raised) => {
                Err(CommandError::new(ErrorKind::SignedOut, "Abgemeldet"))
            }
            result = work => result,
        }
    }

    /// Bricht alles ab, was mit `run` läuft oder beginnt, solange der
    /// Rückgabewert lebt.
    pub(super) fn raise(&self) -> Raised<'_> {
        self.0.send_replace(true);
        Raised(&self.0)
    }
}

pub(super) struct Raised<'a>(&'a watch::Sender<bool>);

impl Drop for Raised<'_> {
    fn drop(&mut self) {
        self.0.send_replace(false);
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

        let raised = signal.raise();
        let held = tokio::time::timeout(Duration::from_secs(5), lock.lock())
            .await
            .expect("Abmelden wartet auf den Abgleich");
        // Auch was währenddessen beginnt, hält das Abmelden nicht auf.
        let late = sync(signal.clone(), lock.clone()).await;
        for result in [running.await.unwrap(), waiting.await.unwrap(), late] {
            assert_eq!(result.unwrap_err().kind, ErrorKind::SignedOut);
        }
        drop(held);
        drop(raised);

        // Nach der nächsten Anmeldung läuft wieder alles.
        assert_eq!(signal.run(async { Ok(1) }).await.unwrap(), 1);
    }
}
