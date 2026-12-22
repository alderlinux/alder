use alder_domain::AppId;
use std::cell::RefCell;
use std::rc::Rc;

use super::entry::AppEntry;
use super::mime::MimeType;
use super::port::{Apps, AppsError, Change, Subscription};

/// The starting state of an [`Apps`] implementation: what is installed and what the user chose.
/// The conformance suite builds the adapter from the same value, so the two start equal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fixture {
    /// The installed apps, in any order.
    pub entries: Vec<AppEntry>,
    /// The explicit defaults the user chose.
    pub defaults: Vec<(MimeType, AppId)>,
    /// The terminal, if the system has one.
    pub terminal: Option<AppId>,
    /// The startup apps.
    pub startup: Vec<AppId>,
}

/// A change [`FakeApps`] was asked to make, in the order it was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// `set_default` was called, and succeeded.
    SetDefault(MimeType, AppId),
    /// `set_startup` was called, and succeeded.
    SetStartup(AppId, bool),
}

type Callback = Rc<dyn Fn(&Change)>;
type Listener = (u64, Callback);

#[derive(Default)]
struct State {
    fixture: Fixture,
    log: Vec<Request>,
    failure: Option<AppsError>,
    listeners: Vec<Listener>,
    next_listener: u64,
}

/// An in-memory [`Apps`]: built from a [`Fixture`], records the changes it was asked for, can be
/// told to fail, and announces changes to watchers. For model tests and app fixtures.
///
/// Cloning gives another handle on the same state.
#[derive(Clone, Default)]
pub struct FakeApps {
    state: Rc<RefCell<State>>,
}

fn key(e: &AppEntry) -> (String, &str) {
    (e.name.to_lowercase(), e.id.as_str())
}

impl FakeApps {
    /// A fake that starts as `fixture` says.
    pub fn new(fixture: &Fixture) -> Self {
        let fake = Self::default();
        fake.state.borrow_mut().fixture = fixture.clone();
        fake
    }

    /// From a literal list of entries, with no defaults, terminal or startup apps.
    pub fn with_entries(entries: Vec<AppEntry>) -> Self {
        Self::new(&Fixture {
            entries,
            ..Fixture::default()
        })
    }

    /// Every call that reaches the "database" fails with `error` until [`heal`](Self::heal). The
    /// failing call changes nothing and is not logged.
    pub fn fail_with(&self, error: AppsError) {
        self.state.borrow_mut().failure = Some(error);
    }

    /// Calls work again.
    pub fn heal(&self) {
        self.state.borrow_mut().failure = None;
    }

    /// The changes made so far, oldest first.
    pub fn requests(&self) -> Vec<Request> {
        self.state.borrow().log.clone()
    }

    /// Installs `entry`, or replaces the one with its id. Announces `Installed` or `Updated`.
    pub fn install(&self, entry: AppEntry) {
        let id = entry.id.clone();
        let existed = {
            let mut s = self.state.borrow_mut();
            let slot = s.fixture.entries.iter_mut().find(|e| e.id == entry.id);
            match slot {
                Some(e) => {
                    *e = entry;
                    true
                }
                None => {
                    s.fixture.entries.push(entry);
                    false
                }
            }
        };
        self.announce(&if existed {
            Change::Updated(id)
        } else {
            Change::Installed(id)
        });
    }

    /// Removes the app, if installed. Announces `Removed`.
    pub fn uninstall(&self, app: &AppId) {
        let was = {
            let mut s = self.state.borrow_mut();
            let before = s.fixture.entries.len();
            s.fixture.entries.retain(|e| &e.id != app);
            s.fixture.entries.len() != before
        };
        if was {
            self.announce(&Change::Removed(app.clone()));
        }
    }

    fn announce(&self, change: &Change) {
        // Collect first: a callback must not be called with the state borrowed.
        let listeners: Vec<Callback> = self
            .state
            .borrow()
            .listeners
            .iter()
            .map(|(_, f)| Rc::clone(f))
            .collect();
        for f in listeners {
            f(change);
        }
    }

    fn check(&self) -> Result<(), AppsError> {
        let failure = self.state.borrow().failure.clone();
        match failure {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    fn sorted(&self) -> Vec<AppEntry> {
        let mut all = self.state.borrow().fixture.entries.clone();
        all.sort_by(|a, b| key(a).cmp(&key(b)));
        all.dedup_by(|a, b| a.id == b.id);
        all
    }

    fn find(&self, app: &AppId) -> Option<AppEntry> {
        self.sorted().into_iter().find(|e| &e.id == app)
    }

    fn handlers(&self, mime: &MimeType) -> Vec<AppEntry> {
        let mut found: Vec<AppEntry> = self
            .sorted()
            .into_iter()
            .filter(|e| e.shown && e.opens(mime))
            .collect();
        let chosen = self
            .state
            .borrow()
            .fixture
            .defaults
            .iter()
            .find(|(m, _)| m == mime)
            .map(|(_, a)| a.clone());
        if let Some(pos) = chosen.and_then(|c| found.iter().position(|e| e.id == c)) {
            let first = found.remove(pos);
            found.insert(0, first);
        }
        found
    }
}

impl Apps for FakeApps {
    fn list(&self) -> Result<Vec<AppEntry>, AppsError> {
        self.check()?;
        Ok(self.sorted())
    }

    fn handlers_for(&self, mime: &MimeType) -> Result<Vec<AppEntry>, AppsError> {
        self.check()?;
        Ok(self.handlers(mime))
    }

    fn default_for(&self, mime: &MimeType) -> Result<Option<AppEntry>, AppsError> {
        self.check()?;
        Ok(self.handlers(mime).into_iter().next())
    }

    fn set_default(&self, mime: &MimeType, app: &AppId) -> Result<(), AppsError> {
        self.check()?;
        let entry = self
            .find(app)
            .ok_or_else(|| AppsError::UnknownApp(app.clone()))?;
        if !(entry.shown && entry.opens(mime)) {
            return Err(AppsError::NotAHandler {
                app: app.clone(),
                mime: mime.clone(),
            });
        }
        let already = self.handlers(mime).first().is_some_and(|e| &e.id == app);
        {
            let mut s = self.state.borrow_mut();
            s.fixture.defaults.retain(|(m, _)| m != mime);
            s.fixture.defaults.push((mime.clone(), app.clone()));
            s.log.push(Request::SetDefault(mime.clone(), app.clone()));
        }
        if !already {
            self.announce(&Change::DefaultChanged(mime.clone()));
        }
        Ok(())
    }

    fn default_terminal(&self) -> Result<Option<AppEntry>, AppsError> {
        self.check()?;
        let id = self.state.borrow().fixture.terminal.clone();
        Ok(id.and_then(|id| self.find(&id)))
    }

    fn startup(&self) -> Result<Vec<AppEntry>, AppsError> {
        self.check()?;
        let ids = self.state.borrow().fixture.startup.clone();
        Ok(self
            .sorted()
            .into_iter()
            .filter(|e| ids.contains(&e.id))
            .collect())
    }

    fn set_startup(&self, app: &AppId, on: bool) -> Result<(), AppsError> {
        self.check()?;
        if self.find(app).is_none() {
            return Err(AppsError::UnknownApp(app.clone()));
        }
        let was = self.state.borrow().fixture.startup.contains(app);
        {
            let mut s = self.state.borrow_mut();
            s.fixture.startup.retain(|a| a != app);
            if on {
                s.fixture.startup.push(app.clone());
            }
            s.log.push(Request::SetStartup(app.clone(), on));
        }
        if was != on {
            self.announce(&Change::StartupChanged(app.clone()));
        }
        Ok(())
    }

    fn watch(&self, on_change: Box<dyn Fn(&Change)>) -> Subscription {
        let id = {
            let mut s = self.state.borrow_mut();
            let id = s.next_listener;
            s.next_listener = s.next_listener.saturating_add(1);
            s.listeners.push((id, Rc::from(on_change)));
            id
        };
        Box::new(Guard {
            state: Rc::clone(&self.state),
            id,
        })
    }
}

struct Guard {
    state: Rc<RefCell<State>>,
    id: u64,
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Ok(mut s) = self.state.try_borrow_mut() {
            s.listeners.retain(|(id, _)| *id != self.id);
        }
    }
}
