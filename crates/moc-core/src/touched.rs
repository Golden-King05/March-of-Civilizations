//! Which places have changed since they were last looked over, so that a check of the whole world need only go
//! over what could have changed.

use std::collections::BTreeSet;

/// The keys changed since the last [`Touched::take`].
///
/// It is bookkeeping, not part of the game: it is not saved, it never makes two ledgers differ, and a new or loaded
/// one counts everything as changed.
#[derive(Debug, Clone)]
pub struct Touched<K> {
    everything: bool,
    keys: BTreeSet<K>,
}

impl<K> Default for Touched<K> {
    fn default() -> Self {
        Self {
            everything: true,
            keys: BTreeSet::new(),
        }
    }
}

impl<K> PartialEq for Touched<K> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl<K: Ord> Touched<K> {
    pub fn add(&mut self, key: K) {
        if !self.everything {
            self.keys.insert(key);
        }
    }

    pub fn add_everything(&mut self) {
        self.everything = true;
        self.keys.clear();
    }

    /// What has changed, and starts afresh. `None` where it may be anything.
    pub fn take(&mut self) -> Option<BTreeSet<K>> {
        let keys = std::mem::take(&mut self.keys);
        (!std::mem::replace(&mut self.everything, false)).then_some(keys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_record_counts_everything_and_then_only_what_is_added() {
        let mut touched = Touched::<u32>::default();
        touched.add(1);
        assert_eq!(touched.take(), None);
        assert_eq!(touched.take(), Some(BTreeSet::new()));
        touched.add(2);
        touched.add(2);
        assert_eq!(touched.take(), Some(BTreeSet::from([2])));
        touched.add(3);
        touched.add_everything();
        assert_eq!(touched.take(), None);
    }
}
