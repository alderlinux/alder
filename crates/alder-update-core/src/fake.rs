//! The fake of all three ports: deployments that behave as bootc's do across restarts, a
//! registry, and a list of what was announced. Any call can fail, or be the one during which the
//! power goes, before or after its effect.

use alder_domain::ImageDigest;

use crate::port::{Announce, Deployments, PortError, Registry};
use crate::status::{BootcStatus, Deployment, Origin, Signature};

/// A call that reached the fake and had its effect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    /// [`Deployments::fetch`].
    Fetch(ImageDigest),
    /// [`Deployments::verify`].
    Verify(ImageDigest),
    /// [`Deployments::stage`].
    Stage(ImageDigest),
    /// [`Deployments::roll_back`].
    RollBack,
    /// [`Announce::update_ready`].
    Announced(ImageDigest),
    /// [`Announce::rolled_back`].
    RolledBackNotice(ImageDigest),
}

/// What goes wrong with the next call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// It fails and nothing happens.
    Fail(PortError),
    /// The power goes before its effect.
    PowerLost,
    /// The power goes after its effect, before the answer.
    PowerLostAfter,
}

/// The fake. Its fields are the world, and a test sets them.
#[derive(Clone, Debug)]
pub struct FakeSystem {
    /// The deployments.
    pub status: BootcStatus,
    /// What the registry offers.
    pub newest: ImageDigest,
    /// Images whose signature the policy refuses.
    pub unsigned: Vec<ImageDigest>,
    /// Every effect, in order.
    pub calls: Vec<Call>,
    /// Fails the next call.
    pub fault: Option<Fault>,
    /// The power is off: every call fails until [`FakeSystem::boot`].
    pub dead: bool,
}

fn deployment(digest: ImageDigest) -> Deployment {
    Deployment {
        digest,
        version: None,
    }
}

impl FakeSystem {
    /// A machine freshly installed from `booted`, following a registry that offers `newest`.
    #[must_use]
    pub fn new(booted: ImageDigest, newest: ImageDigest) -> Self {
        Self {
            status: BootcStatus {
                booted: deployment(booted),
                staged: None,
                rollback: None,
                rollback_queued: false,
                origin: Some(Origin {
                    image: "registry.example/alder:stable".to_owned(),
                    transport: "registry".to_owned(),
                }),
                signature: Signature::ContainerPolicy,
            },
            newest,
            unsigned: Vec::new(),
            calls: Vec::new(),
            fault: None,
            dead: false,
        }
    }

    /// The machine starts again. A queued rollback applies however it went down; a staged image
    /// takes over only after an orderly shutdown.
    pub fn boot(&mut self, orderly: bool) {
        let s = &mut self.status;
        if s.rollback_queued {
            if let Some(previous) = s.rollback.take() {
                s.rollback = Some(std::mem::replace(&mut s.booted, previous));
            }
        } else if orderly && let Some(next) = s.staged.take() {
            s.rollback = Some(std::mem::replace(&mut s.booted, next));
        }
        s.staged = None;
        s.rollback_queued = false;
        self.fault = None;
        self.dead = false;
    }

    fn call<A>(&mut self, effect: impl FnOnce(&mut Self) -> A) -> Result<A, PortError> {
        if self.dead {
            return Err(PortError::Interrupted);
        }
        match self.fault.take() {
            Some(Fault::Fail(e)) => Err(e),
            Some(Fault::PowerLost) => {
                self.dead = true;
                Err(PortError::Interrupted)
            }
            Some(Fault::PowerLostAfter) => {
                effect(self);
                self.dead = true;
                Err(PortError::Interrupted)
            }
            None => Ok(effect(self)),
        }
    }
}

impl Deployments for FakeSystem {
    fn status(&mut self) -> Result<BootcStatus, PortError> {
        self.call(|s| s.status.clone())
    }

    fn fetch(&mut self, image: &ImageDigest) -> Result<(), PortError> {
        self.call(|s| s.calls.push(Call::Fetch(image.clone())))
    }

    fn verify(&mut self, image: &ImageDigest) -> Result<(), PortError> {
        if self.unsigned.contains(image) {
            return Err(PortError::Refused);
        }
        self.call(|s| s.calls.push(Call::Verify(image.clone())))
    }

    fn stage(&mut self, image: &ImageDigest) -> Result<(), PortError> {
        self.call(|s| {
            s.status.staged = Some(deployment(image.clone()));
            // As bootc: a new deployment takes over the order a queued rollback had asked for.
            s.status.rollback_queued = false;
            s.calls.push(Call::Stage(image.clone()));
        })
    }

    fn roll_back(&mut self) -> Result<(), PortError> {
        if self.status.rollback.is_none() {
            return Err(PortError::Refused);
        }
        self.call(|s| {
            s.status.rollback_queued = !s.status.rollback_queued;
            s.status.staged = None;
            s.calls.push(Call::RollBack);
        })
    }
}

impl Registry for FakeSystem {
    fn newest(&mut self) -> Result<ImageDigest, PortError> {
        self.call(|s| s.newest.clone())
    }
}

impl Announce for FakeSystem {
    fn update_ready(&mut self, image: &ImageDigest) -> Result<(), PortError> {
        self.call(|s| s.calls.push(Call::Announced(image.clone())))
    }

    fn rolled_back(&mut self, failed: &ImageDigest) -> Result<(), PortError> {
        self.call(|s| s.calls.push(Call::RolledBackNotice(failed.clone())))
    }
}
