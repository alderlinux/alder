//! `MemRecents`: the fake [`Recents`], built from a literal list. It sits beside
//! [`MemFs`](crate::MemFs) rather than in it so that one value can be handed to code that wants
//! `Tree` and code that wants `Recents` without `list` being ambiguous.

use alder_domain::AppId;

use crate::recents::{
    Noted, Recent, Recents, RecentsCall, RecentsChange, RecentsError, RecentsEvents, RecentsPolicy,
    RecentsPublisher,
};
use crate::{Mtime, Path};

/// An in-memory [`Recents`].
#[derive(Clone, Debug, Default)]
pub struct MemRecents {
    entries: Vec<Recent>,
    log: Vec<RecentsCall>,
    watchers: Vec<RecentsPublisher>,
    unavailable: bool,
}

impl MemRecents {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an entry whose file is there.
    pub fn with(mut self, path: &Path, app: &AppId, opened: Mtime) -> Self {
        self.entries.push(Recent {
            path: path.clone(),
            opened,
            app: app.clone(),
            present: true,
        });
        self
    }

    /// Adds an entry whose file is gone.
    pub fn with_missing(mut self, path: &Path, app: &AppId, opened: Mtime) -> Self {
        self.entries.push(Recent {
            path: path.clone(),
            opened,
            app: app.clone(),
            present: false,
        });
        self
    }

    /// Every call made through the port, in order.
    pub fn calls(&self) -> &[RecentsCall] {
        &self.log
    }

    /// Makes the list unreachable ([`RecentsError::Unavailable`]) or reachable again.
    pub fn set_unavailable(&mut self, unavailable: bool) {
        self.unavailable = unavailable;
    }

    fn ready(&self) -> Result<(), RecentsError> {
        if self.unavailable {
            Err(RecentsError::Unavailable)
        } else {
            Ok(())
        }
    }

    fn announce(&mut self, change: RecentsChange) {
        self.watchers.retain(|w| w.send(change.clone()));
    }
}

impl Recents for MemRecents {
    fn list(&self, limit: usize) -> Result<Vec<Recent>, RecentsError> {
        self.ready()?;
        let mut all = self.entries.clone();
        all.sort_by(|a, b| b.opened.cmp(&a.opened).then_with(|| a.path.cmp(&b.path)));
        all.truncate(limit);
        Ok(all)
    }

    fn note_opened(
        &mut self,
        path: &Path,
        app: &AppId,
        now: Mtime,
        policy: &RecentsPolicy,
    ) -> Result<Noted, RecentsError> {
        self.ready()?;
        if !policy.allows(path) {
            self.log.push(RecentsCall::Skipped(path.clone()));
            return Ok(Noted::Skipped);
        }
        self.log.push(RecentsCall::Noted {
            path: path.clone(),
            app: app.clone(),
            now,
        });
        let entries = &mut self.entries;
        match entries.iter_mut().find(|r| &r.path == path) {
            Some(entry) => {
                entry.opened = entry.opened.max(now);
                entry.app = app.clone();
                entry.present = true;
            }
            None => entries.push(Recent {
                path: path.clone(),
                opened: now,
                app: app.clone(),
                present: true,
            }),
        }
        if let Some(max_age) = policy.max_age {
            let oldest = now.millis().saturating_sub(max_age);
            entries.retain(|r| r.opened.millis() >= oldest);
        }
        entries.sort_by(|a, b| b.opened.cmp(&a.opened).then_with(|| a.path.cmp(&b.path)));
        entries.truncate(policy.keep);
        self.announce(RecentsChange::Noted(path.clone()));
        Ok(Noted::Recorded)
    }

    fn forget(&mut self, path: &Path) -> Result<(), RecentsError> {
        self.ready()?;
        self.log.push(RecentsCall::Forgotten(path.clone()));
        self.entries.retain(|r| &r.path != path);
        self.announce(RecentsChange::Forgotten(path.clone()));
        Ok(())
    }

    fn clear(&mut self) -> Result<(), RecentsError> {
        self.ready()?;
        self.log.push(RecentsCall::Cleared);
        self.entries.clear();
        self.announce(RecentsChange::Cleared);
        Ok(())
    }

    fn subscribe(&mut self) -> Result<RecentsEvents, RecentsError> {
        self.ready()?;
        let (publisher, events) = RecentsEvents::channel();
        self.watchers.push(publisher);
        Ok(events)
    }
}
