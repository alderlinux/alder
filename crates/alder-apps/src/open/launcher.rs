use core::fmt;
use groves_core::port::{Groves, PortError};
use std::cell::RefCell;
use std::rc::Rc;

use super::plan::{Launch, Step};
use alder_domain::AppId;

/// Why a launch failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchError {
    /// The app is not installed.
    NotInstalled(AppId),
    /// No terminal is installed.
    NoTerminal,
    /// The program could not be started. The words are for a log.
    Failed(String),
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled(a) => write!(f, "{a} is not installed"),
            Self::NoTerminal => f.write_str("no terminal is installed"),
            Self::Failed(why) => write!(f, "could not start: {why}"),
        }
    }
}

impl std::error::Error for LaunchError {}

/// The one place another app's process is started. `alder-apps-gio` implements it; every other
/// crate takes it as a parameter.
pub trait Launcher {
    /// Carries out one [`Launch`] and returns once the request is made (it does not wait for the
    /// app to exit).
    ///
    /// # Errors
    /// [`LaunchError`] if the app is not installed, there is no terminal, or the start failed.
    fn launch(&self, what: &Launch) -> Result<(), LaunchError>;
}

#[derive(Default)]
struct FakeState {
    launched: Vec<Launch>,
    fail_next: Option<LaunchError>,
}

/// A [`Launcher`] that records what it was asked to launch and can be told to fail. Cloning shares
/// the record.
#[derive(Clone, Default)]
pub struct FakeLauncher {
    state: Rc<RefCell<FakeState>>,
}

impl FakeLauncher {
    /// A fake that launches anything.
    pub fn new() -> Self {
        Self::default()
    }

    /// What it was asked to launch, oldest first (failed launches are not recorded).
    pub fn launched(&self) -> Vec<Launch> {
        self.state.borrow().launched.clone()
    }

    /// The next launch fails with `error`.
    pub fn fail_next(&self, error: LaunchError) {
        self.state.borrow_mut().fail_next = Some(error);
    }
}

impl Launcher for FakeLauncher {
    fn launch(&self, what: &Launch) -> Result<(), LaunchError> {
        let mut s = self.state.borrow_mut();
        if let Some(e) = s.fail_next.take() {
            return Err(e);
        }
        s.launched.push(what.clone());
        Ok(())
    }
}

/// Why a plan stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunError {
    /// Starting a grove failed at step `at`.
    Grove {
        /// The index of the step.
        at: usize,
        /// What Groves said.
        error: PortError,
    },
    /// A launch failed at step `at`.
    Launch {
        /// The index of the step.
        at: usize,
        /// What the launcher said.
        error: LaunchError,
    },
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Grove { error, .. } => write!(f, "{error}"),
            Self::Launch { error, .. } => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for RunError {}

/// Carries out a plan in order and stops at the first failure; later steps are not tried.
///
/// # Errors
/// [`RunError`] names the step that failed and why.
pub fn run(steps: &[Step], groves: &dyn Groves, launcher: &dyn Launcher) -> Result<(), RunError> {
    for (at, step) in steps.iter().enumerate() {
        match step {
            Step::StartGrove(name) => groves
                .start(name)
                .map_err(|error| RunError::Grove { at, error })?,
            Step::Launch(l) => launcher
                .launch(l)
                .map_err(|error| RunError::Launch { at, error })?,
        }
    }
    Ok(())
}
