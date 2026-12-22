//! When a changed document is due to be written: one second after the last change, and no later
//! than [`MAX_MS`] after the first unwritten one, on whatever clock the driver passes in.

use crate::DocumentId;
use std::collections::BTreeMap;

/// Quiet time after which a change is written.
pub const IDLE_MS: u64 = 1_000;
/// The longest a change waits while typing goes on. Under ED2's ten seconds by more than the
/// driver's tick, so the write itself lands inside the bound.
pub const MAX_MS: u64 = 9_000;

/// The unwritten changes of every document, by time of the first and the last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Timers(BTreeMap<DocumentId, (u64, u64)>);

impl Timers {
    /// `id`'s text changed at `now` (milliseconds, monotonic).
    pub fn changed(&mut self, id: DocumentId, now: u64) {
        self.0
            .entry(id)
            .and_modify(|(_, last)| *last = now)
            .or_insert((now, now));
    }

    /// The documents to write now. They are forgotten: a later change starts a new wait.
    pub fn due(&mut self, now: u64) -> Vec<DocumentId> {
        let due: Vec<_> = self
            .0
            .iter()
            .filter(|(_, (first, last))| {
                now.saturating_sub(*last) >= IDLE_MS || now.saturating_sub(*first) >= MAX_MS
            })
            .map(|(&id, _)| id)
            .collect();
        for id in &due {
            self.0.remove(id);
        }
        due
    }

    /// Every waiting document, whatever its age: the window is closing.
    pub fn take_all(&mut self) -> Vec<DocumentId> {
        std::mem::take(&mut self.0).into_keys().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_and_the_ceiling() {
        let mut t = Timers::default();
        let id = DocumentId(1);
        t.changed(id, 0);
        assert!(t.due(999).is_empty());
        assert_eq!(t.due(1_000), [id]);
        assert!(t.due(5_000).is_empty());
        for at in (0..MAX_MS).step_by(500) {
            t.changed(id, 10_000 + at);
            assert!(t.due(10_000 + at).is_empty());
        }
        assert_eq!(t.due(10_000 + MAX_MS), [id]);
    }
}
