//! Which of two states of a note is newer.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// How two versions stand to each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    /// The same one.
    Same,
    /// The first knows everything about the second, and more.
    Newer,
    /// The other way round.
    Older,
    /// Both were changed without knowing of each other.
    Apart,
}

/// Counts the changes by every device (a "version vector"): the version that knows all changes of
/// another one is newer, whatever the clocks say.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Version(BTreeMap<String, u64>);

impl Version {
    /// Counts a change by `device`. The time `now` keeps the count growing even if the device lost
    /// its memory of older counts.
    pub fn changed_by(&mut self, device: &str, now: i64) {
        let count = self.0.entry(device.to_owned()).or_default();
        *count = count
            .saturating_add(1)
            .max(u64::try_from(now).unwrap_or_default());
    }

    /// Also knows everything about `other` from now on.
    #[must_use]
    pub fn joined(&self, other: &Version) -> Version {
        let mut all = self.clone();
        for (device, count) in &other.0 {
            let mine = all.0.entry(device.clone()).or_default();
            *mine = (*mine).max(*count);
        }
        all
    }

    fn knows(&self, other: &Version) -> bool {
        let mut counts = other.0.iter();
        counts.all(|(device, count)| self.0.get(device).is_some_and(|mine| mine >= count))
    }

    /// How this version stands to `other`.
    pub fn relation(&self, other: &Version) -> Relation {
        match (self.knows(other), other.knows(self)) {
            (true, true) => Relation::Same,
            (true, false) => Relation::Newer,
            (false, true) => Relation::Older,
            (false, false) => Relation::Apart,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_one_that_knows_more_is_newer() {
        let mut a = Version::default();
        a.changed_by("a", 0);
        let mut b = a.clone();
        assert_eq!(a.relation(&b), Relation::Same);
        b.changed_by("b", -7);
        assert_eq!(a.relation(&b), Relation::Older);
        assert_eq!(b.relation(&a), Relation::Newer);
        a.changed_by("a", 5000);
        assert_eq!(a.relation(&b), Relation::Apart);
        let both = a.joined(&b);
        assert_eq!(both, b.joined(&a));
        assert_eq!(both.relation(&a), Relation::Newer);
        assert_eq!(both.relation(&b), Relation::Newer);
    }
}
