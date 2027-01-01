//! Wie viel ein Konto Google noch fragen darf.
//!
//! Gmail zählt jede Anfrage in Einheiten und erlaubt je Nutzer 6.000 in der Minute. Der
//! Zähler gehört zur Sitzung: Alle Clients eines Kontos teilen ihn sich.
//!
//! Daneben dürfen nur so viele Mails am Tag hinaus. Ist das erschöpft, wartet nur das Senden, und
//! vielleicht für Stunden ([`Budget::stop_sending`]).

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

/// Dasselbe für das Senden.
const FIRST_SEND_PAUSE: Duration = Duration::from_secs(60);
const MAX_SEND_PAUSE: Duration = Duration::from_secs(60 * 60);
/// Länger dauert ein Limit für den Tag nicht, auch wenn die Uhren auseinandergehen.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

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
    /// Vorher nimmt Gmail keine Mails zum Senden an, in Sekunden seit 1970: Im Ruhezustand des
    /// Rechners liefe ein `Instant` nicht weiter.
    sending_from: Option<i64>,
    /// So oft war das Senden gesperrt, seit zuletzt eine Mail hinausging.
    send_stops: u32,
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

    /// Gmail nimmt vorerst keine Mails mehr an, vielleicht mit einer Angabe, wie lange. Gibt
    /// zurück, wann es ab `now` (Sekunden seit 1970) weitergeht.
    pub fn stop_sending(&self, told: Option<Duration>, now: i64) -> Duration {
        let mut state = self.state();
        let doubled = FIRST_SEND_PAUSE.saturating_mul(1 << state.send_stops.min(6));
        let pause = told.unwrap_or(doubled.min(MAX_SEND_PAUSE));
        let pause = pause.clamp(FIRST_PAUSE, DAY);
        state.send_stops += 1;
        state.sending_from = Some(now.saturating_add_unsigned(pause.as_secs()));
        pause
    }

    /// Wie lange das Senden ab `now` noch warten muss; `None`: gar nicht.
    pub fn sending_stopped(&self, now: i64) -> Option<Duration> {
        let left = self.state().sending_from? - now;
        // Wurde die Uhr zurückgestellt, gilt die Angabe nicht mehr.
        let left = Duration::from_secs(u64::try_from(left).ok()?);
        (!left.is_zero() && left <= DAY).then_some(left)
    }

    /// Gmail hat eine Mail gesendet.
    pub fn sent(&self) {
        let mut state = self.state();
        state.send_stops = 0;
        state.sending_from = None;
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

    #[tokio::test(start_paused = true)]
    async fn only_sending_waits_for_the_sending_limit() {
        const NOW: i64 = 1_798_189_200;
        let budget = Budget::default();
        let left = |now| budget.sending_stopped(now).map(|left| left.as_secs());
        assert_eq!(left(NOW), None);
        let stop = |told| budget.stop_sending(told, NOW).as_secs();
        assert_eq!(stop(Some(Duration::from_secs(7_200))), 7_200);
        assert_eq!(seconds(budget.spend(1)).await, 0);
        assert_eq!(left(NOW + 200), Some(7_000));
        assert_eq!(left(NOW + 7_200), None);
        // Die Uhr ging um Tage falsch.
        assert_eq!(left(NOW - 200_000), None);

        budget.sent();
        assert_eq!(left(NOW), None);
        for expected in [60, 120, 240, 480, 960, 1_920, 3_600, 3_600] {
            assert_eq!(stop(None), expected);
        }
        assert_eq!(stop(Some(Duration::MAX)), 86_400);
    }
}
