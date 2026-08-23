//! Shared readiness-loop pacing (Stage 15).
//!
//! Providers previously slept a fixed 200 ms between readiness checks, which
//! added a flat delay to every fast startup. The adaptive poll checks early and
//! backs off to the historical cadence, bounded by the same deadline.

use std::time::Duration;

const INITIAL_DELAY_MS: u64 = 25;
const MAX_DELAY_MS: u64 = 200;

#[derive(Debug)]
pub struct AdaptivePoll {
    delay_ms: u64,
}

impl Default for AdaptivePoll {
    fn default() -> Self {
        Self::new()
    }
}

impl AdaptivePoll {
    pub fn new() -> Self {
        Self {
            delay_ms: INITIAL_DELAY_MS,
        }
    }

    /// Sleeps until the next readiness check, doubling the interval up to the
    /// 200 ms cap.
    pub fn sleep(&mut self) {
        std::thread::sleep(Duration::from_millis(self.delay_ms));
        self.delay_ms = (self.delay_ms.saturating_mul(2)).min(MAX_DELAY_MS);
    }

    #[cfg(test)]
    pub fn next_delay_ms(&self) -> u64 {
        self.delay_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_grow_monotonically_and_cap_at_200ms() {
        let mut poll = AdaptivePoll::new();
        assert_eq!(poll.next_delay_ms(), 25);
        let mut seen = Vec::new();
        for _ in 0..6 {
            poll.sleep();
            seen.push(poll.next_delay_ms());
        }
        // 25 -> 50 -> 100 -> 200 -> 200 -> 200
        assert_eq!(seen, vec![50, 100, 200, 200, 200, 200]);
    }

    #[test]
    fn default_matches_new() {
        assert_eq!(AdaptivePoll::default().next_delay_ms(), 25);
    }
}
