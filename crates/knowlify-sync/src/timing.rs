//! When to connect to a device that was heard.

use std::time::{Duration, Instant};

/// If both hear each other, one gets this head start, so that they do not call each other at once.
const HEAD_START: Duration = Duration::from_secs(4);

/// Rest after a round: ten times as long as it took, within these bounds. So large notes that change all the
/// time do not fill the network.
const LEAST_REST: Duration = Duration::from_secs(3);
const MOST_REST: Duration = Duration::from_secs(60);

/// A device counts as there for so long after it was heard.
const PRESENT: Duration = Duration::from_secs(15);

/// What was heard from another device, and when to connect to it.
#[derive(Debug, Clone, Default)]
pub struct Timing {
    heard: Option<Instant>,
    /// Since when its notes are known to differ.
    differs: Option<Instant>,
    rest: Option<Instant>,
    /// The last round had problems.
    is_stuck: bool,
    /// The states of both after such a round. Another one right away would not solve anything.
    settled: Option<[String; 2]>,
}

impl Timing {
    /// A beacon arrived. `digests` are the states here and there; `goes_first` = this device has the head
    /// start. Returns whether to connect now.
    pub fn heard(&mut self, digests: [&str; 2], goes_first: bool, now: Instant) -> bool {
        self.heard = Some(now);
        if digests[0] == digests[1] {
            self.differs = None;
            return false;
        }
        if std::mem::take(&mut self.is_stuck) {
            self.settled = Some(digests.map(str::to_owned));
        }
        let since = *self.differs.get_or_insert(now);
        let is_settled = self.settled.as_ref().is_some_and(|s| *s == digests);
        let rest = self.rest.map(|end| {
            let extra = if is_settled {
                MOST_REST
            } else {
                Duration::ZERO
            };
            end + extra
        });
        let wait = if goes_first {
            Duration::ZERO
        } else {
            HEAD_START
        };
        now >= since + wait && rest.is_none_or(|end| now >= end)
    }

    /// A round began at `start` and is over, whether it worked or not. `is_stuck` = some notes could not be
    /// made alike.
    pub fn finished(&mut self, is_stuck: bool, start: Instant, now: Instant) {
        let took = now.saturating_duration_since(start);
        self.rest = Some(now + (took * 10).clamp(LEAST_REST, MOST_REST));
        self.is_stuck = is_stuck;
        self.settled = None;
        self.differs = None;
    }

    /// Whether the device is there.
    pub fn is_present(&self, now: Instant) -> bool {
        self.heard.is_some_and(|heard| now < heard + PRESENT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_connects_at_once_and_the_other_only_if_nothing_happens() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let (mut a, mut b) = (Timing::default(), Timing::default());
        assert!(!a.is_present(at(0)));
        assert!(!a.heard(["1", "1"], true, at(0)));
        assert!(a.heard(["1", "2"], true, at(1)));
        assert!(!b.heard(["2", "1"], false, at(1)));
        assert!(!b.heard(["2", "1"], false, at(4)));
        assert!(b.heard(["2", "1"], false, at(5)));
        assert!(b.is_present(at(19)) && !b.is_present(at(20)));
    }

    #[test]
    fn there_is_a_rest_after_a_round() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut a = Timing::default();
        a.finished(false, at(0), at(1));
        assert!(!a.heard(["1", "2"], true, at(10)));
        assert!(a.heard(["1", "2"], true, at(11)));
        // Something could not be made alike: not again and again.
        a.finished(true, at(11), at(11));
        assert!(!a.heard(["1", "2"], true, at(12)));
        assert!(a.heard(["1", "3"], true, at(14)));
        assert!(!a.heard(["1", "2"], true, at(73)));
        assert!(a.heard(["1", "2"], true, at(74)));
    }
}
