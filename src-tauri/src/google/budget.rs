//! Wie viel ein Konto Google noch fragen darf.
//!
//! Gmail zählt jede Anfrage in Einheiten und erlaubt je Nutzer 6.000 in der Minute. Der
//! Zähler gehört zur Sitzung: Alle Clients eines Kontos teilen ihn sich.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use tokio::time::Instant;

const WINDOW: Duration = Duration::from_secs(60);
const LIMIT: u32 = 6_000;

/// So viel lässt das Nachholen älterer Mails frei, damit niemand beim Öffnen eines Ordners
/// darauf wartet.
const RESERVE: u32 = 1_200;

/// Pause nach der ersten Drosselung, wenn Google keine nennt; danach jedes Mal doppelt so lang.
const FIRST_PAUSE: Duration = Duration::from_secs(1);
const MAX_PAUSE: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) struct Budget(Mutex<State>);

#[derive(Default)]
struct State {
    /// Was in der letzten Minute verbraucht wurde, das älteste zuerst.
    spent: VecDeque<(Instant, u32)>,
    /// Google hat gedrosselt; vorher geht nichts hinaus.
    paused_until: Option<Instant>,
    /// Drosselungen, seit zuletzt etwas gelang.
    throttles: u32,
}

impl State {
    /// Wie lange es dauert, bis `units` unter `limit` Platz haben; `None`: jetzt.
    fn wait(&mut self, units: u32, limit: u32) -> Option<Duration> {
        let now = Instant::now();
        while let Some((at, _)) = self.spent.front()
            && now.duration_since(*at) >= WINDOW
        {
            self.spent.pop_front();
        }
        let paused = self.paused_until.filter(|until| *until > now);
        let mut used: u32 = self.spent.iter().map(|(_, units)| units).sum();
        let mut free_at = paused;
        for (at, spent) in &self.spent {
            if used + units <= limit {
                break;
            }
            used -= spent;
            free_at = free_at.max(Some(*at + WINDOW));
        }
        free_at.map(|at| at.duration_since(now))
    }
}

impl Budget {
    /// Wartet, bis `units` erlaubt sind, und verbucht sie.
    pub async fn spend(&self, units: u32) {
        loop {
            let wait = {
                let mut state = self.state();
                let wait = state.wait(units, LIMIT);
                if wait.is_none() {
                    state.spent.push_back((Instant::now(), units));
                }
                wait
            };
            match wait {
                Some(wait) => tokio::time::sleep(wait).await,
                None => return,
            }
        }
    }

    /// Ob ältere Mails für `units` jetzt nachkommen können, ohne andere aufzuhalten.
    pub fn has_spare(&self, units: u32) -> bool {
        self.state().wait(units, LIMIT - RESERVE).is_none()
    }

    /// Wartet, bis [`Self::has_spare`] gilt; verbucht nichts.
    pub async fn spare(&self, units: u32) {
        loop {
            let wait = self.state().wait(units, LIMIT - RESERVE);
            match wait {
                Some(wait) => tokio::time::sleep(wait).await,
                None => return,
            }
        }
    }

    /// Google hat gedrosselt, vielleicht mit einer Wartezeit. Gibt zurück, wie lange nun
    /// nichts hinausgeht.
    pub fn throttled(&self, told: Option<Duration>) -> Duration {
        let mut state = self.state();
        let now = Instant::now();
        // Gleichzeitige Anfragen scheitern zusammen; das zählt einmal.
        if let Some(until) = state.paused_until.filter(|until| *until > now) {
            let until = told.map_or(until, |told| until.max(now + told));
            state.paused_until = Some(until);
            return until.duration_since(now);
        }
        let doubled = FIRST_PAUSE.saturating_mul(1 << state.throttles.min(6));
        let pause = told.unwrap_or(doubled.min(MAX_PAUSE)).max(FIRST_PAUSE);
        state.throttles += 1;
        state.paused_until = Some(now + pause);
        pause
    }

    /// Google hat geantwortet, ohne zu drosseln.
    pub fn answered(&self) {
        let mut state = self.state();
        // Eine Antwort, die noch unterwegs war, beendet keine Pause.
        if state.paused_until.is_none_or(|at| at <= Instant::now()) {
            state.throttles = 0;
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().expect("Sperre nicht vergiftet")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn seconds(work: impl Future<Output = ()>) -> u64 {
        let start = Instant::now();
        work.await;
        start.elapsed().as_secs_f64().round() as u64
    }

    #[tokio::test(start_paused = true)]
    async fn a_minute_has_six_thousand_units() {
        let budget = Budget::default();
        assert_eq!(seconds(budget.spend(4_000)).await, 0);
        tokio::time::advance(Duration::from_secs(20)).await;
        assert_eq!(seconds(budget.spend(2_000)).await, 0);
        // Erst wenn die ersten 4.000 eine Minute her sind.
        assert_eq!(seconds(budget.spend(20)).await, 40);
        assert_eq!(seconds(budget.spend(3_980)).await, 0);
        assert_eq!(seconds(budget.spend(1)).await, 20);
    }

    #[tokio::test(start_paused = true)]
    async fn older_mail_leaves_room_for_clicks() {
        let budget = Budget::default();
        budget.spend(LIMIT - RESERVE).await;
        assert!(!budget.has_spare(1));
        assert_eq!(seconds(budget.spend(RESERVE)).await, 0);
        assert_eq!(seconds(budget.spare(1_000)).await, 60);
        assert!(budget.has_spare(1_000));
    }

    #[tokio::test(start_paused = true)]
    async fn pauses_double_until_google_answers() {
        let budget = Budget::default();
        let pause = |told| budget.throttled(told).as_secs();
        for expected in [1, 2, 4, 8, 16, 32, 60, 60] {
            assert_eq!(pause(None), expected);
            // Was gleichzeitig unterwegs war, zählt nicht noch einmal.
            assert_eq!(pause(None), expected);
            budget.answered();
            assert_eq!(seconds(budget.spend(1)).await, expected);
        }
        budget.answered();
        assert_eq!(pause(None), 1);
        assert_eq!(pause(Some(Duration::from_secs(7))), 7);
        assert_eq!(seconds(budget.spare(1)).await, 7);
        assert_eq!(pause(Some(Duration::ZERO)), 1);
    }
}
