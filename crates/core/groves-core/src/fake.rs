//! A scripted [`Groves`]: the fake every model test uses.
//!
//! It behaves as the interface documents: unknown names are `NotFound`,
//! `Start` and `OpenTerminal` leave a grove running, `Stop` leaves it
//! stopped, and each change is announced to the watchers. A test scripts
//! faults with [`FakeGroves::fail_next`].

use crate::definition::Definition;
use crate::port::{
    Change, ContainerCgroup, GroveInfo, GroveRecords, GroveResources, GroveState, Groves,
    MilliCores, PortError, Resources, Row, Subscription,
};
use crate::record::{rebuild, record_of, Record, RecordError};
use groves_kernel::GroveId;
use groves_kernel::GroveName;
use std::cell::RefCell;
use std::num::NonZeroU64;
use std::path::PathBuf;
use std::rc::Rc;

type Watcher = Rc<dyn Fn(&Change)>;
type ResourceWatcher = Rc<dyn Fn(&Resources)>;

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
    /// Scripted limits: a grove not listed has none.
    limits: Vec<(GroveName, Option<MilliCores>, Option<NonZeroU64>)>,
    resource_watchers: Vec<(u64, ResourceWatcher)>,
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

struct ResourceGuard {
    id: u64,
    inner: Rc<RefCell<Inner>>,
}

impl Drop for ResourceGuard {
    fn drop(&mut self) {
        self.inner
            .borrow_mut()
            .resource_watchers
            .retain(|(i, _)| *i != self.id);
    }
}

/// The cgroup the fake gives a grove while it runs.
fn fake_cgroup(name: &GroveName) -> Option<ContainerCgroup> {
    ContainerCgroup::parse(&format!(
        "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-{name}.scope"
    ))
    .ok()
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
        let before = self.row(name);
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
        self.announce_resources_if_changed(before);
    }

    /// Script a grove's limits (the Limits sheet): `None` is no limit. Announced when it changes.
    pub fn set_limits(
        &self,
        name: &GroveName,
        cpu_limit: Option<MilliCores>,
        memory_limit: Option<NonZeroU64>,
    ) {
        let before = self.row(name);
        {
            let mut inner = self.inner.borrow_mut();
            inner.limits.retain(|(n, _, _)| n != name);
            inner.limits.push((name.clone(), cpu_limit, memory_limit));
        }
        self.announce_resources_if_changed(before);
    }

    /// The row `Resources` gives for a grove now: a cgroup while its container runs.
    fn row(&self, name: &GroveName) -> Option<Resources> {
        let inner = self.inner.borrow();
        let g = inner.groves.iter().find(|g| &g.name == name)?;
        let (cpu_limit, memory_limit) = inner
            .limits
            .iter()
            .find(|(n, _, _)| n == name)
            .map_or((None, None), |(_, c, m)| (*c, *m));
        let runs = matches!(g.state, GroveState::Running | GroveState::Updating);
        Some(Resources {
            name: name.clone(),
            cgroup: if runs { fake_cgroup(name) } else { None },
            cpu_limit,
            memory_limit,
        })
    }

    fn announce_resources_if_changed(&self, before: Option<Resources>) {
        let Some(name) = before.as_ref().map(|r| r.name.clone()) else {
            return;
        };
        let after = self.row(&name);
        if let Some(after) = after.filter(|a| Some(a) != before.as_ref()) {
            let watchers: Vec<ResourceWatcher> = self
                .inner
                .borrow()
                .resource_watchers
                .iter()
                .map(|(_, w)| Rc::clone(w))
                .collect();
            for w in watchers {
                w(&after);
            }
        }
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

impl GroveResources for FakeGroves {
    fn resources(&self) -> Result<Vec<Resources>, PortError> {
        self.take_failure()?;
        let names: Vec<GroveName> = self
            .inner
            .borrow()
            .groves
            .iter()
            .map(|g| g.name.clone())
            .collect();
        Ok(names.iter().filter_map(|n| self.row(n)).collect())
    }

    fn watch_resources(&self, on_change: Box<dyn Fn(&Resources)>) -> Subscription {
        let id = {
            let mut inner = self.inner.borrow_mut();
            inner.next_id = inner.next_id.wrapping_add(1);
            let id = inner.next_id;
            inner.resource_watchers.push((id, Rc::from(on_change)));
            id
        };
        Box::new(ResourceGuard {
            id,
            inner: Rc::clone(&self.inner),
        })
    }
}
