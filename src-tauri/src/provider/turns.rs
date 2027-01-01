//! Wer gerade an welcher Mail der Outbox arbeitet.
//!
//! Ein großer Entwurf ist lange zum Anbieter unterwegs. Wer ihn sendet, verwirft, verlegt oder
//! weiterschreibt, wartet nicht so lange: Er beendet den Upload ([`Halt`]). An anderen Mails geht
//! es ohnehin weiter.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard, watch};

/// So lange hat ein beendeter Upload noch, um ordentlich aufzuhören. Ist der letzte Teil schon
/// unterwegs, kommt meist gleich die Antwort, und dann ist nichts offen.
const GRACE: Duration = Duration::from_millis(if cfg!(test) { 500 } else { 5_000 });

/// Die Mails der Outbox eines Kontos, mit denen gerade jemand arbeitet.
#[derive(Default)]
pub struct Turns(Mutex<HashMap<String, Arc<Slot>>>);

#[derive(Default)]
struct Slot {
    lock: Arc<AsyncMutex<()>>,
    calls: watch::Sender<Calls>,
}

#[derive(Default)]
struct Calls {
    /// So viele wollen die Mail für sich.
    waiting: usize,
    /// So oft hat sie sich geändert.
    changes: u64,
}

/// Solange es das gibt, arbeitet niemand sonst an der Mail.
pub struct Turn {
    _lock: OwnedMutexGuard<()>,
    /// Hält den Platz in der Liste.
    _slot: Arc<Slot>,
}

/// Sagt einem Upload, dass sein Stand nicht mehr gebraucht wird.
pub struct Halt {
    calls: watch::Receiver<Calls>,
    changes: u64,
    /// Nur bei [`Halt::never`]; sonst hält ihn der `Turn`.
    _sender: Option<watch::Sender<Calls>>,
}

impl Turns {
    fn slots(&self) -> MutexGuard<'_, HashMap<String, Arc<Slot>>> {
        self.0.lock().expect("Sperre nicht vergiftet")
    }

    fn slot(&self, id: &str) -> Arc<Slot> {
        let mut slots = self.slots();
        slots.retain(|_, slot| Arc::strong_count(slot) > 1);
        slots.entry(id.to_owned()).or_default().clone()
    }

    /// Nimmt sich die Mail `id`; ein Upload, der mit ihr läuft, endet.
    pub async fn take(&self, id: &str) -> Turn {
        let slot = self.slot(id);
        let waiting = Waiting::on(&slot);
        let lock = slot.lock.clone().lock_owned().await;
        drop(waiting);
        Turn {
            _lock: lock,
            _slot: slot,
        }
    }

    /// Nimmt sich den Entwurf `id`, um ihn hochzuladen. Was sich ab jetzt daran ändert, beendet
    /// den Upload; seinen Inhalt also erst danach lesen.
    pub async fn take_for_upload(&self, id: &str) -> (Turn, Halt) {
        let slot = self.slot(id);
        let lock = slot.lock.clone().lock_owned().await;
        let calls = slot.calls.subscribe();
        let changes = calls.borrow().changes;
        let turn = Turn {
            _lock: lock,
            _slot: slot,
        };
        let halt = Halt {
            calls,
            changes,
            _sender: None,
        };
        (turn, halt)
    }

    /// Die Mail `id` hat sich eben geändert; was davon gerade hinausgeht, ist überholt.
    pub fn changed(&self, id: &str) {
        if let Some(slot) = self.slots().get(id) {
            slot.calls.send_modify(|calls| calls.changes += 1);
        }
    }
}

impl Halt {
    /// Für einen Upload, den niemand beendet.
    pub fn never() -> Self {
        let (sender, calls) = watch::channel(Calls::default());
        Self {
            calls,
            changes: 0,
            _sender: Some(sender),
        }
    }

    /// Wartet, bis der Upload enden soll.
    pub async fn raised(&self) {
        let is_over = |calls: &Calls| calls.waiting > 0 || calls.changes != self.changes;
        // Der Sender lebt so lange wie der `Turn` dazu oder `self`.
        let _ = self.calls.clone().wait_for(is_over).await;
    }

    /// Wartet, bis er schon längst zu Ende sein müsste.
    pub async fn overdue(&self) {
        self.raised().await;
        tokio::time::sleep(GRACE).await;
    }
}

/// Zählt jemanden mit, der wartet, auch wenn er es aufgibt.
struct Waiting<'a>(&'a Slot);

impl<'a> Waiting<'a> {
    fn on(slot: &'a Slot) -> Self {
        slot.calls.send_modify(|calls| calls.waiting += 1);
        Self(slot)
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.calls.send_modify(|calls| calls.waiting -= 1);
    }
}

#[cfg(test)]
mod tests {
    use tokio::time::{Instant, timeout};

    use super::*;

    const LONG: Duration = Duration::from_secs(3_600);

    async fn is_raised(halt: &Halt) -> bool {
        timeout(LONG, halt.raised()).await.is_ok()
    }

    #[tokio::test(start_paused = true)]
    async fn an_upload_ends_for_whoever_needs_the_mail() {
        let turns = Turns::default();
        let (turn, halt) = turns.take_for_upload("a").await;
        drop(turns.take("b").await);
        turns.changed("b");
        assert!(!is_raised(&halt).await);

        // Wer es aufgibt, zählt nicht mehr.
        assert!(timeout(LONG, turns.take("a")).await.is_err());
        assert!(!is_raised(&halt).await);
        let upload = async {
            halt.raised().await;
            drop(turn);
        };
        let start = Instant::now();
        let (taken, ()) = tokio::join!(turns.take("a"), upload);
        assert_eq!(start.elapsed(), Duration::ZERO);

        // Solange jemand sie hat, beginnt kein Upload.
        let next = timeout(LONG, turns.take_for_upload("a")).await;
        assert!(next.is_err());
        drop(taken);
        let (_turn, halt) = turns.take_for_upload("a").await;
        assert!(!is_raised(&halt).await);
    }

    #[tokio::test(start_paused = true)]
    async fn only_later_changes_end_an_upload() {
        let turns = Turns::default();
        turns.changed("a");
        let (turn, halt) = turns.take_for_upload("a").await;
        assert!(!is_raised(&halt).await);
        turns.changed("a");
        let start = Instant::now();
        halt.raised().await;
        assert_eq!(start.elapsed(), Duration::ZERO);
        halt.overdue().await;
        assert_eq!(start.elapsed(), GRACE);
        drop(turn);
        let (_turn, halt) = turns.take_for_upload("a").await;
        assert!(!is_raised(&halt).await);
        assert!(!is_raised(&Halt::never()).await);
        assert_eq!(turns.slots().len(), 1);
    }
}
