//! A scripted [`Groves`]: the fake every model test uses.
//!
//! It behaves as the interface documents: unknown names are `NotFound`,
//! `Start` and `OpenTerminal` leave a grove running, `Stop` leaves it
//! stopped, and each change is announced to the watchers. A test scripts
//! faults with [`FakeGroves::fail_next`].

use crate::definition::Definition;
use crate::port::{
    Change, GroveInfo, GroveRecords, GroveState, Groves, PortError, Row, Subscription,
};
use crate::record::{rebuild, record_of, Record, RecordError};
use groves_kernel::GroveId;
use groves_kernel::GroveName;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

type Watcher = Rc<dyn Fn(&Change)>;

/// A request the fake received, in the order it arrived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// `start`
    Start(GroveName),
    /// `stop`
    Stop(GroveName),
    /// `open_terminal`
    OpenTerminal(GroveName),
}

#[derive(Default)]
struct Inner {
    unavailable: bool,
    requests: Vec<Request>,
    groves: Vec<GroveInfo>,
    fail_next: Option<PortError>,
    terminals: Vec<GroveName>,
    watchers: Vec<(u64, Watcher)>,
    next_id: u64,
    definitions: Vec<Definition>,
    left_out: Vec<String>,
}

/// The fake. Cloning shares the script.
#[derive(Clone, Default)]
pub struct FakeGroves {
    inner: Rc<RefCell<Inner>>,
}

struct Guard {
    id: u64,
    inner: Rc<RefCell<Inner>>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.inner
            .borrow_mut()
            .watchers
            .retain(|(i, _)| *i != self.id);
    }
}

impl FakeGroves {
    /// A fake with these groves, homes under `groves_root`. A row that is
    /// not a valid grove is skipped: a script cannot be malformed.
    #[must_use]
    pub fn new(groves_root: impl Into<PathBuf>, rows: &[Row]) -> Self {
        let root: PathBuf = groves_root.into();
        let groves = rows
            .iter()
            .filter_map(|r| GroveInfo::from_row(r, &root).ok())
            .collect();
        Self {
            inner: Rc::new(RefCell::new(Inner {
                groves,
                ..Inner::default()
            })),
        }
    }

    /// Script the definitions Home backup sees (what `definitions` returns and `rebuild` checks
    /// names against), and the paths it is asked to leave out.
    #[must_use]
    pub fn with_definitions(self, definitions: Vec<Definition>, left_out: Vec<String>) -> Self {
        {
            let mut inner = self.inner.borrow_mut();
            inner.definitions = definitions;
            inner.left_out = left_out;
        }
        self
    }

    /// The definitions now, including those a rebuild added.
    #[must_use]
    pub fn definitions_now(&self) -> Vec<Definition> {
        self.inner.borrow().definitions.clone()
    }

    /// A fake whose service is not there: every call fails with
    /// [`PortError::Unavailable`].
    #[must_use]
    pub fn unavailable() -> Self {
        let fake = Self::default();
        fake.inner.borrow_mut().unavailable = true;
        fake
    }

    /// Every start, stop and open-terminal request received, in order,
    /// including those that failed.
    #[must_use]
    pub fn requests(&self) -> Vec<Request> {
        self.inner.borrow().requests.clone()
    }

    /// Make the next call fail with this error.
    pub fn fail_next(&self, error: PortError) {
        self.inner.borrow_mut().fail_next = Some(error);
    }

    /// The groves a terminal was opened in, in order.
    #[must_use]
    pub fn terminals_opened(&self) -> Vec<GroveName> {
        self.inner.borrow().terminals.clone()
    }

    /// Script a change as the service would announce it.
    pub fn set_state(&self, name: &GroveName, state: GroveState, updates: Option<u32>) {
        let change = {
            let mut inner = self.inner.borrow_mut();
            let Some(g) = inner.groves.iter_mut().find(|g| &g.name == name) else {
                return;
            };
            g.state = state.clone();
            g.updates = updates;
            Change::Changed {
                name: name.clone(),
                state,
                updates,
            }
        };
        self.announce(&change);
    }

    /// Script a grove's removal.
    pub fn remove(&self, name: &GroveName) {
        self.inner.borrow_mut().groves.retain(|g| &g.name != name);
        self.announce(&Change::Removed(name.clone()));
    }

    fn announce(&self, change: &Change) {
        let watchers: Vec<Watcher> = self
            .inner
            .borrow()
            .watchers
            .iter()
            .map(|(_, w)| Rc::clone(w))
            .collect();
        for w in watchers {
            w(change);
        }
    }

    fn take_failure(&self) -> Result<(), PortError> {
        if self.inner.borrow().unavailable {
            return Err(PortError::Unavailable(
                "the scripted service is absent".to_owned(),
            ));
        }
        self.inner.borrow_mut().fail_next.take().map_or(Ok(()), Err)
    }

    fn require(&self, name: &GroveName) -> Result<(), PortError> {
        self.take_failure()?;
        if self.inner.borrow().groves.iter().any(|g| &g.name == name) {
            Ok(())
        } else {
            Err(PortError::NotFound(name.as_str().to_owned()))
        }
    }
}

impl Groves for FakeGroves {
    fn list(&self) -> Result<Vec<GroveInfo>, PortError> {
        self.take_failure()?;
        Ok(self.inner.borrow().groves.clone())
    }

    fn start(&self, name: &GroveName) -> Result<(), PortError> {
        self.inner
            .borrow_mut()
            .requests
            .push(Request::Start(name.clone()));
        self.require(name)?;
        self.set_state(name, GroveState::Running, None);
        Ok(())
    }

    fn stop(&self, name: &GroveName) -> Result<(), PortError> {
        self.inner
            .borrow_mut()
            .requests
            .push(Request::Stop(name.clone()));
        self.require(name)?;
        self.set_state(name, GroveState::Stopped, None);
        Ok(())
    }

    fn open_terminal(&self, name: &GroveName) -> Result<(), PortError> {
        self.inner
            .borrow_mut()
            .requests
            .push(Request::OpenTerminal(name.clone()));
        self.require(name)?;
        self.set_state(name, GroveState::Running, None);
        self.inner.borrow_mut().terminals.push(name.clone());
        Ok(())
    }

    fn watch(&self, on_change: Box<dyn Fn(&Change)>) -> Subscription {
        let id = {
            let mut inner = self.inner.borrow_mut();
            inner.next_id = inner.next_id.wrapping_add(1);
            let id = inner.next_id;
            inner.watchers.push((id, Rc::from(on_change)));
            id
        };
        Box::new(Guard {
            id,
            inner: Rc::clone(&self.inner),
        })
    }
}

impl GroveRecords for FakeGroves {
    fn definitions(&self) -> Result<Vec<Record>, PortError> {
        self.take_failure()?;
        Ok(self
            .inner
            .borrow()
            .definitions
            .iter()
            .filter_map(record_of)
            .collect())
    }

    fn leave_out(&self) -> Result<Vec<String>, PortError> {
        self.take_failure()?;
        Ok(self.inner.borrow().left_out.clone())
    }

    fn rebuild(&self, record: &Record) -> Result<(), PortError> {
        self.take_failure()?;
        let (existing, n) = {
            let mut inner = self.inner.borrow_mut();
            inner.next_id = inner.next_id.wrapping_add(1);
            (inner.definitions.clone(), inner.next_id)
        };
        let fresh = GroveId::parse(&format!("{:032x}", u128::from(n) | (1 << 100)))
            .map_err(|e| PortError::Refused(e.to_string()))?;
        match rebuild(record, &existing, fresh) {
            Ok(def) => {
                self.inner.borrow_mut().definitions.push(def);
                Ok(())
            }
            Err(RecordError::Refused(groves_kernel::rebuild::Refusal::NameTaken)) => {
                Err(PortError::NameTaken(record.name.clone()))
            }
            Err(e) => Err(PortError::Refused(e.to_string())),
        }
    }
}
