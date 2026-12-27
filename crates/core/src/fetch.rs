//! How often something online may be asked: one polite fetcher for every widget that goes online. It keeps to
//! the widget's interval, waits longer after each error, honours a server that asks to wait, and asks nothing
//! while the computer is offline.

/// What is known about one address. Seconds may be any steady clock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Polite {
    /// When it was last asked.
    pub asked: Option<f64>,
    /// An answer is out.
    pub busy: bool,
    /// Errors in a row.
    pub fails: u32,
    /// Not before this, whatever happens.
    pub not_before: f64,
}

/// The longest wait after errors.
pub const MAX_WAIT: f64 = 3600.0;

impl Polite {
    /// When it may be asked next, `every` seconds apart when all goes well. `None` while an answer is out.
    pub fn next(&self, every: f64) -> Option<f64> {
        if self.busy {
            return None;
        }
        let after = match self.asked {
            None => 0.0,
            Some(t) if self.fails == 0 => t + every,
            // 30 s, 1 min, 2 min … up to an hour, but never more often than usual.
            Some(t) => t + (30.0 * 2f64.powi(self.fails as i32 - 1)).min(MAX_WAIT).max(every.min(30.0)),
        };
        Some(after.max(self.not_before))
    }
    /// Is it time to ask? Never while offline.
    pub fn due(&self, now: f64, every: f64, online: bool) -> bool {
        online && self.next(every).is_some_and(|t| now >= t)
    }
    pub fn start(&mut self, now: f64) {
        self.asked = Some(now);
        self.busy = true;
    }
    pub fn ok(&mut self) {
        self.busy = false;
        self.fails = 0;
    }
    /// It went wrong; `retry_after` is what the server asked for, in seconds.
    pub fn failed(&mut self, now: f64, retry_after: Option<u64>) {
        self.busy = false;
        self.fails = (self.fails + 1).min(16);
        if let Some(s) = retry_after {
            self.not_before = now + (s as f64).min(6.0 * MAX_WAIT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_its_distance_and_waits_after_errors() {
        let mut p = Polite::default();
        assert!(p.due(0.0, 300.0, true));
        assert!(!p.due(0.0, 300.0, false), "nothing while offline");
        p.start(0.0);
        assert!(!p.due(1000.0, 300.0, true), "one at a time");
        p.ok();
        assert_eq!(p.next(300.0), Some(300.0));
        p.start(300.0);
        p.failed(301.0, None);
        assert_eq!(p.next(300.0), Some(330.0));
        p.start(330.0);
        p.failed(331.0, None);
        assert_eq!(p.next(300.0), Some(390.0));
        for _ in 0..20 {
            p.start(1000.0);
            p.failed(1000.0, None);
        }
        assert_eq!(p.next(300.0), Some(1000.0 + MAX_WAIT));
        p.start(5000.0);
        p.failed(5000.0, Some(7200));
        assert_eq!(p.next(300.0), Some(12_200.0), "the server's wish counts");
        p.start(13_000.0);
        p.ok();
        assert_eq!(p.next(2.0), Some(13_002.0));
    }
}
