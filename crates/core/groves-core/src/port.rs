//! The Groves port: the one way any other Alder process learns about groves.
//!
//! The port is plain data and a trait. `groves-client` implements it over
//! `dev.alderlinux.Groves1` on the session bus; [`crate::fake::FakeGroves`]
//! implements it with a script, so an app's model is tested without a bus.
//! The same checks run against both ([`crate::conformance`]).
//!
//! # The public API
//!
//! - [`Groves`]: `list`, `default_grove`, `start`, `stop`, `open_terminal`
//!   and `watch`. Opening an editor is not part of the port: `alder-apps`
//!   launches VS Code in a grove for every app.
//! - [`GroveInfo`] (name, monogram, dye, state, updates, default, home),
//!   [`GroveState`] (unknown words are carried), [`Row`] (the wire row),
//!   [`Change`] and [`Subscription`].
//! - [`PortError`]: `Unavailable` ("Groves is not available"), `NotFound`,
//!   `Refused` and `Malformed`.
//! - [`crate::fake::FakeGroves`], [`crate::conformance`] and
//!   [`crate::location::locate`]. After this merges, a change to a signature
//!   is a new issue.

use crate::curated::{identify, Tile};
use groves_kernel::{GroveName, ImageRef};
use std::any::Any;
use std::path::{Path, PathBuf};

/// A grove's state as the bus words say it. The interface may add words
/// within version 1, so an unknown word is carried, not rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroveState {
    /// First start in progress.
    Creating,
    /// The container exists and is not running.
    Stopped,
    /// The container is running.
    Running,
    /// A package update is running.
    Updating,
    /// Needs attention.
    Error,
    /// Podman has no container for this grove.
    ImageMissing,
    /// Removal in progress.
    Deleting,
    /// A word a later version of the interface added.
    Other(String),
}

impl GroveState {
    /// Read a state word.
    #[must_use]
    pub fn parse(word: &str) -> Self {
        match word {
            "creating" => Self::Creating,
            "stopped" => Self::Stopped,
            "running" => Self::Running,
            "updating" => Self::Updating,
            "error" => Self::Error,
            "image-missing" => Self::ImageMissing,
            "deleting" => Self::Deleting,
            other => Self::Other(other.to_owned()),
        }
    }

    /// The word as the bus says it.
    #[must_use]
    pub fn word(&self) -> &str {
        match self {
            Self::Creating => "creating",
            Self::Stopped => "stopped",
            Self::Running => "running",
            Self::Updating => "updating",
            Self::Error => "error",
            Self::ImageMissing => "image-missing",
            Self::Deleting => "deleting",
            Self::Other(w) => w,
        }
    }
}

/// One row of `List`, exactly as the wire has it: `(sssib)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The grove's name.
    pub name: String,
    /// The image reference it was made from.
    pub image: String,
    /// The state word.
    pub state: String,
    /// Packages with updates waiting, or `-1` when not checked.
    pub updates: i32,
    /// Whether new terminal tabs open in it.
    pub is_default: bool,
}

/// A grove as every other process sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroveInfo {
    /// The name.
    pub name: GroveName,
    /// The monogram letter of its tile.
    pub monogram: char,
    /// The dye of its tile.
    pub dye: Tile,
    /// Its state.
    pub state: GroveState,
    /// Packages with updates waiting; `None` when not checked.
    pub updates: Option<u32>,
    /// Whether new terminal tabs open in it.
    pub is_default: bool,
    /// Its home: `<groves root>/<name>`.
    pub home: PathBuf,
}

impl GroveInfo {
    /// Build from a wire row.
    ///
    /// # Errors
    ///
    /// [`PortError::Malformed`] when the name is not a grove name.
    pub fn from_row(row: &Row, groves_root: &Path) -> Result<Self, PortError> {
        let name = GroveName::parse(&row.name)
            .map_err(|e| PortError::Malformed(format!("grove name {:?}: {e}", row.name)))?;
        let dye =
            ImageRef::parse(&row.image).map_or(Tile::Slate, |image| identify(&image, &name).tile);
        Ok(Self {
            monogram: name.monogram(),
            dye,
            state: GroveState::parse(&row.state),
            updates: u32::try_from(row.updates).ok(),
            is_default: row.is_default,
            home: groves_root.join(name.as_str()),
            name,
        })
    }
}

/// A change the service announces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A grove appeared, or its state or update count changed.
    Changed {
        /// Which grove.
        name: GroveName,
        /// Its state now.
        state: GroveState,
        /// Its waiting updates; `None` when not checked.
        updates: Option<u32>,
    },
    /// A grove is gone.
    Removed(GroveName),
}

/// Why a call failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PortError {
    /// The service is not on the bus, or the bus is not there.
    #[error("Groves is not available: {0}")]
    Unavailable(String),
    /// `dev.alderlinux.Groves1.Error.NotFound`: there is no such grove.
    #[error("there is no grove called {0}")]
    NotFound(String),
    /// `dev.alderlinux.Groves1.Error.NameTaken`: a grove of that name exists, so it was not rebuilt.
    #[error("a grove called {0} exists")]
    NameTaken(String),
    /// The service refused the call, with its words.
    #[error("Groves refused: {0}")]
    Refused(String),
    /// The service said something the interface does not allow.
    #[error("Groves answered with something unexpected: {0}")]
    Malformed(String),
}

/// What a watcher holds on to: dropping it stops the watch.
pub type Subscription = Box<dyn Any>;

/// What Home backup asks of Groves (#570): the groves as records, the paths a backup leaves out,
/// and the rebuild of one record. Answered without a window (#345).
pub trait GroveRecords {
    /// One record for each grove Groves made; an adopted Distrobox box is not listed.
    ///
    /// # Errors
    ///
    /// [`PortError`] when the service cannot be asked or answers wrongly.
    fn definitions(&self) -> Result<Vec<crate::record::Record>, PortError>;

    /// Paths under Home, `/` being Home (`/.config/groves/groves.json`), that Groves rebuilds
    /// itself. A grove's home is never among them.
    ///
    /// # Errors
    ///
    /// As [`GroveRecords::definitions`].
    fn leave_out(&self) -> Result<Vec<String>, PortError>;

    /// Create the grove a record describes, over a home that is there or not. Never replaces.
    ///
    /// # Errors
    ///
    /// [`PortError::NameTaken`] when a grove of that name exists, [`PortError::Refused`] for
    /// any other refusal, or as [`GroveRecords::definitions`].
    fn rebuild(&self, record: &crate::record::Record) -> Result<(), PortError>;
}

/// Every other Alder process asks about groves through this, and nothing else.
pub trait Groves {
    /// Every grove, in the order Groves' window shows them.
    ///
    /// # Errors
    ///
    /// [`PortError`] when the service cannot be asked or answers wrongly.
    fn list(&self) -> Result<Vec<GroveInfo>, PortError>;

    /// The grove new terminal tabs open in, if one is chosen.
    ///
    /// # Errors
    ///
    /// As [`Groves::list`].
    fn default_grove(&self) -> Result<Option<GroveInfo>, PortError> {
        Ok(self.list()?.into_iter().find(|g| g.is_default))
    }

    /// Start a stopped grove.
    ///
    /// # Errors
    ///
    /// [`PortError::NotFound`] for an unknown grove, or as [`Groves::list`].
    fn start(&self, name: &GroveName) -> Result<(), PortError>;

    /// Stop a running grove.
    ///
    /// # Errors
    ///
    /// As [`Groves::start`].
    fn stop(&self, name: &GroveName) -> Result<(), PortError>;

    /// Open a terminal inside the grove, starting it first when stopped.
    ///
    /// # Errors
    ///
    /// As [`Groves::start`].
    fn open_terminal(&self, name: &GroveName) -> Result<(), PortError>;

    /// Call `on_change` for every announced change until the returned value
    /// is dropped. Calls arrive on the thread that owns the main loop.
    fn watch(&self, on_change: Box<dyn Fn(&Change)>) -> Subscription;
}
