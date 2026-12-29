//! The ports. `alder-update` (#154) implements them with bootc, skopeo and the notification
//! service; [`FakeSystem`](crate::FakeSystem) implements them for tests.

use std::fmt;

use alder_domain::ImageDigest;

use crate::status::BootcStatus;

/// Why a call did not do what it was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortError {
    /// It stopped part way: a lost connection, a killed process, lost power.
    Interrupted,
    /// It was refused or failed: a bad signature, a registry error, unreadable output.
    Refused,
}

impl fmt::Display for PortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Interrupted => "the call was interrupted",
            Self::Refused => "the call was refused",
        })
    }
}

impl std::error::Error for PortError {}

/// The system's deployments. No method removes or unpins one.
pub trait Deployments {
    /// Reads them now.
    ///
    /// # Errors
    ///
    /// [`PortError`] if they cannot be read.
    fn status(&mut self) -> Result<BootcStatus, PortError>;

    /// Downloads an image. The booted and rollback deployments are as before, whatever happens.
    ///
    /// # Errors
    ///
    /// [`PortError`] if the image did not arrive.
    fn fetch(&mut self, image: &ImageDigest) -> Result<(), PortError>;

    /// Returns `Ok` only if this image passed the signature policy.
    ///
    /// # Errors
    ///
    /// [`PortError::Refused`] if it did not.
    fn verify(&mut self, image: &ImageDigest) -> Result<(), PortError>;

    /// Makes a verified image take over at the next restart.
    ///
    /// # Errors
    ///
    /// [`PortError`] if nothing was staged.
    fn stage(&mut self, image: &ImageDigest) -> Result<(), PortError>;

    /// Queues the previous image for the next restart. Called twice before a restart, the second
    /// call takes the first back, as `bootc rollback` does; the machine never does that.
    ///
    /// # Errors
    ///
    /// [`PortError`] if nothing was queued.
    fn roll_back(&mut self) -> Result<(), PortError>;
}

/// The registry the machine follows.
pub trait Registry {
    /// The newest image published for this machine.
    ///
    /// # Errors
    ///
    /// [`PortError`] if the registry did not answer.
    fn newest(&mut self) -> Result<ImageDigest, PortError>;
}

/// The one thing the person is told.
pub trait Announce {
    /// An image waits for a restart.
    ///
    /// # Errors
    ///
    /// [`PortError`] if it could not be shown. It is not tried again (U5: at most once).
    fn update_ready(&mut self, image: &ImageDigest) -> Result<(), PortError>;

    /// The machine went back automatically because `failed` did not start properly.
    ///
    /// # Errors
    ///
    /// [`PortError`] if it could not be shown. It is not tried again (U5: at most once).
    fn rolled_back(&mut self, _failed: &ImageDigest) -> Result<(), PortError> {
        Ok(())
    }
}
