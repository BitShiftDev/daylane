//! Takt für Abgleiche, die im Hintergrund seltener laufen als der Abruf.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Merkt sich, wann etwas zuletzt gelang, und sagt, ob es wieder fällig ist.
/// Vor dem ersten Mal und nach einem Fehlschlag ist es das immer.
pub(crate) struct Interval {
    every: Duration,
    last: Mutex<Option<Instant>>,
}

impl Interval {
    pub(crate) fn new(every: Duration) -> Self {
        Self {
            every,
            last: Mutex::new(None),
        }
    }

    pub(crate) fn is_due(&self) -> bool {
        self.last
            .lock()
            .expect("Sperre nicht vergiftet")
            .is_none_or(|at| at.elapsed() >= self.every)
    }

    /// Es ist gelungen; die Wartezeit beginnt von vorn.
    pub(crate) fn done(&self) {
        *self.last.lock().expect("Sperre nicht vergiftet") = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_due_until_done_and_again_after_the_interval() {
        let hourly = Interval::new(Duration::from_secs(3600));
        assert!(hourly.is_due());
        hourly.done();
        assert!(!hourly.is_due());

        let always = Interval::new(Duration::ZERO);
        always.done();
        assert!(always.is_due());
    }
}
