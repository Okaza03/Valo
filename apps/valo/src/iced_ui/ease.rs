//! Small movements: a value that eases to where it should be. Potato mode
//! turns them all off.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

static STILL: AtomicBool = AtomicBool::new(false);

/// Potato mode: everything is where it should be at once.
pub fn set_still(on: bool) {
    STILL.store(on, Relaxed);
}

pub fn still() -> bool {
    STILL.load(Relaxed)
}

/// How far a movement begun `since` and taking `over` has come, 0 to 1:
/// quick at first, slowing into place.
pub fn progress(since: Instant, over: Duration, now: Instant) -> f32 {
    if still() {
        return 1.0;
    }
    let t = now.saturating_duration_since(since).as_secs_f32() / over.as_secs_f32();
    1.0 - (1.0 - t.min(1.0)).powi(3)
}

/// A value on its way to another.
#[derive(Clone, Copy, Debug)]
pub struct Ease {
    from: f32,
    to: f32,
    since: Instant,
    over: Duration,
}

impl Ease {
    pub fn new(at: f32, over: Duration) -> Self {
        Self {
            from: at,
            to: at,
            since: Instant::now(),
            over,
        }
    }

    pub fn at(&self, now: Instant) -> f32 {
        if self.from == self.to {
            return self.to;
        }
        self.from + (self.to - self.from) * progress(self.since, self.over, now)
    }

    /// Head for `to`, from wherever it is now.
    pub fn aim(&mut self, to: f32, now: Instant) {
        if to != self.to {
            self.from = self.at(now);
            self.to = to;
            self.since = now;
        }
    }

    pub fn moving(&self, now: Instant) -> bool {
        self.from != self.to && !still() && now.saturating_duration_since(self.since) < self.over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_around_from_where_it_is() {
        let s = Duration::from_millis(100);
        let mut e = Ease::new(1.0, s);
        let t = Instant::now();
        assert!(!e.moving(t));
        e.aim(2.0, t);
        let half = t + s / 2;
        let at = e.at(half);
        assert!(at > 1.0 && at < 2.0 && e.moving(half));
        e.aim(1.0, half);
        assert_eq!(e.at(half), at);
        assert_eq!(e.at(half + s), 1.0);
        assert!(!e.moving(half + s));
    }
}
