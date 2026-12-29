//! The update machine: [`step`] takes a state and an event and returns the next state and at most
//! one command.
//!
//! No IO, no clock, no dependencies, `no_std` plus `alloc`. Implements the update state machine
//! (#153) and boot-health trial/confirmation rules (#1503, RFC `2026-12-22-boot-health-and-rollback`).
//!
//! The claims U1 to U6, U11, and U12 are listed in `docs/verification.md`. None is machine proved:
//! the proof toolchain is not set up yet (#78), so what holds is property-tested.
//!
//! What the claims ask of the driver, and nothing here can check:
//!
//! - the [`Record`] of a new state is on disk before its command is carried out;
//! - commands are carried out one at a time, in the order they were returned, and each answer is
//!   given back as an event;
//! - a [`Status`] says what was true when it was read, and nobody else changes the deployments
//!   between the reading that leads to [`Command::Stage`] or [`Command::RollBack`] and that
//!   command;
//! - after a restart of the machine or of the service, the state is [`State::resume`].
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec::Vec;

/// An image's digest, the 32 bytes of its SHA-256. The edge parses the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Digest(pub [u8; 32]);

/// Below this charge, on battery, nothing is downloaded.
pub const MIN_BATTERY_PERCENT: u8 = 40;

/// How many unconfirmed sign-ins on a trial image trigger an automatic rollback (U11).
pub const MAX_FAILED_SIGN_INS: u8 = 2;

/// Whether the running deployment has been confirmed to reach the desk (boot health RFC, #1503).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    /// A newly booted image awaiting its first confirmed session, with the number of sign-ins
    /// on it that ended without confirmation.
    OnTrial(Digest, u8),
    /// An image confirmed to reach the desk (or a deployment carried over from a pre-trial
    /// record).
    Confirmed(Digest),
}

/// What a background download depends on. A service that does not answer (no NetworkManager, no
/// UPower) is not a reason to skip: the edge reports it as `false` or `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Conditions {
    /// There is no network connection.
    pub offline: bool,
    /// The connection is metered, or guessed to be.
    pub metered: bool,
    /// The charge in percent when running on battery and it is known.
    pub battery: Option<u8>,
}

/// Whether a download may start now.
#[must_use]
pub const fn welcome(conditions: Conditions) -> bool {
    let low = match conditions.battery {
        Some(level) => level < MIN_BATTERY_PERCENT,
        None => false,
    };
    !conditions.offline && !conditions.metered && !low
}

/// What the system says about its deployments (`bootc status`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// The running image.
    pub booted: Digest,
    /// The image that takes over at the next restart.
    pub staged: Option<Digest>,
    /// The previous image, kept on disk.
    pub rollback: Option<Digest>,
    /// A rollback was asked for and waits for a restart.
    pub rollback_queued: bool,
    /// The update origin is checked against the signature policy.
    pub policy_enforced: bool,
}

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Time to look for an update: the timer, or the network coming up.
    Tick(Conditions),
    /// The deployments were read.
    Status(Status),
    /// The registry's newest image for this machine.
    Published(Digest),
    /// The image was downloaded.
    Fetched(Digest),
    /// The image's signature was accepted.
    Verified(Digest),
    /// The image takes over at the next restart.
    Staged(Digest),
    /// The command in flight stopped part way.
    Interrupted,
    /// The command in flight was refused or failed: a bad signature, a registry error.
    Refused,
    /// The person asked for the previous system.
    RollBackRequested,
    /// [`Command::RollBack`] was carried out: the previous image starts at the next restart.
    RollBackQueued,
    /// [`Command::RollBack`] failed. It has its own event, so that no other command's failure
    /// is taken for it.
    RollBackFailed,
    /// The person asked for this image, though it was rolled back from.
    Asked(Digest),
    /// Early boot reported the running deployment before the login manager starts.
    Booted(Digest),
    /// A user sign-in on this deployment ended; `bool` says whether the session had confirmed.
    SignInEnded(Digest, bool),
    /// The user's session on this deployment reached the desk and stayed up for the confirmation
    /// window.
    SessionConfirmed(Digest),
}

/// What the driver is asked to do. No command removes or unpins a deployment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Read the deployments and answer with [`Event::Status`].
    ReadStatus,
    /// Ask the registry and answer with [`Event::Published`].
    QueryRegistry,
    /// Download the image and answer with [`Event::Fetched`].
    Fetch(Digest),
    /// Check the image's signature and answer with [`Event::Verified`].
    Verify(Digest),
    /// Make the image take over at the next restart and answer with [`Event::Staged`].
    Stage(Digest),
    /// Say once that the image waits for a restart.
    Notify(Digest),
    /// Say once, on the first confirmed session after an automatic rollback, that the update to
    /// this image did not start properly and the machine went back.
    NotifyRolledBack(Digest),
    /// Go back to the previous image at the next restart. Answer with [`Event::RollBackQueued`]
    /// or [`Event::RollBackFailed`].
    RollBack,
}

/// Where the machine is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// Nothing under way.
    #[default]
    Idle,
    /// Reading the deployments, then the registry.
    Checking,
    /// Downloading.
    Downloading(Digest),
    /// Checking the signature.
    Verifying(Digest),
    /// Verified; reading the deployments again before staging.
    Ready(Digest),
    /// Staging.
    Staging(Digest),
    /// Staged: it takes over at the next restart.
    AwaitingFirstBoot(Digest),
    /// Reading the deployments before a rollback the person asked for.
    AskedToRollBack,
    /// Reading the deployments before an automatic rollback of a trial image that failed to
    /// confirm.
    AutoRollingBack(Digest),
    /// The rollback was commanded and not yet answered. Carries the image being left. Nothing
    /// else is commanded meanwhile: a second `bootc rollback` would take the first one back.
    RollingBack(Digest),
    /// A rollback waits for a restart. Carries the image being left.
    RolledBack(Digest),
    /// The image could not be downloaded, verified or staged. The next tick tries again.
    Failed(Digest),
}

/// What outlives a restart.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    /// Images rolled back from. They are not offered again unless asked for.
    pub rejected: Vec<Digest>,
    /// Images already announced as ready for restart.
    pub notified: Vec<Digest>,
    /// The image the person asked for, until it is staged.
    pub asked: Option<Digest>,
    /// Boot-health state of the running deployment. `None` in records written before boot-health
    /// tracking (treated as [`Health::Confirmed`] when the running deployment is observed).
    pub health: Option<Health>,
    /// Images confirmed to reach the desk at least once. A confirmed image is never put back on
    /// trial or left automatically (U12).
    pub confirmed: Vec<Digest>,
    /// An automatic rollback from this image happened and awaits its one-shot notification on the
    /// first confirmed session after it (U5).
    pub pending_rollback_notice: Option<Digest>,
}

/// The machine's state. It is built by [`State::resume`] and changed by [`step`] only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    phase: Phase,
    record: Record,
    status: Option<Status>,
}

impl State {
    /// The state after a start, from what was on disk.
    #[must_use]
    pub const fn resume(record: Record) -> Self {
        Self {
            phase: Phase::Idle,
            record,
            status: None,
        }
    }

    /// Where the machine is.
    #[must_use]
    pub const fn phase(&self) -> Phase {
        self.phase
    }

    /// What to persist.
    #[must_use]
    pub const fn record(&self) -> &Record {
        &self.record
    }

    /// Boot-health state of the current deployment, if observed.
    #[must_use]
    pub const fn health(&self) -> Option<Health> {
        self.record.health
    }
}

/// One step of the machine. It returns for every state and event (U6). An event that does not
/// belong to the phase, such as a late answer, changes nothing.
#[must_use]
pub fn step(mut state: State, event: Event) -> (State, Option<Command>) {
    let command = match event {
        Event::Tick(conditions) => tick(&mut state, conditions),
        Event::Status(status) => read(&mut state, status),
        Event::Published(digest) => published(&mut state, digest),
        Event::Fetched(digest) => {
            if state.phase == Phase::Downloading(digest) {
                state.phase = Phase::Verifying(digest);
                Some(Command::Verify(digest))
            } else {
                None
            }
        }
        Event::Verified(digest) => {
            if state.phase == Phase::Verifying(digest) {
                state.phase = Phase::Ready(digest);
                Some(Command::ReadStatus)
            } else {
                None
            }
        }
        Event::Staged(digest) => {
            if state.phase == Phase::Staging(digest) {
                if state.record.asked == Some(digest) {
                    state.record.asked = None;
                }
                announce(&mut state, digest)
            } else {
                None
            }
        }
        Event::Interrupted | Event::Refused => {
            stop(&mut state);
            None
        }
        Event::RollBackRequested => {
            if matches!(state.phase, Phase::RollingBack(_)) {
                None
            } else {
                state.phase = Phase::AskedToRollBack;
                Some(Command::ReadStatus)
            }
        }
        Event::RollBackQueued => {
            if let Phase::RollingBack(left) = state.phase {
                state.phase = Phase::RolledBack(left);
            }
            None
        }
        Event::RollBackFailed => {
            if let Phase::RollingBack(left) = state.phase {
                if state.record.pending_rollback_notice == Some(left) {
                    state.record.pending_rollback_notice = None;
                }
                state.phase = Phase::Idle;
            }
            None
        }
        Event::Asked(digest) => {
            forget(&mut state.record.rejected, digest);
            state.record.asked = Some(digest);
            None
        }
        Event::Booted(digest) => booted(&mut state, digest),
        Event::SignInEnded(digest, confirmed) => sign_in_ended(&mut state, digest, confirmed),
        Event::SessionConfirmed(digest) => confirm_session(&mut state, digest),
    };
    (state, command)
}

fn booted(state: &mut State, digest: Digest) -> Option<Command> {
    observe_booted(&mut state.record, digest);
    if matches!(
        state.phase,
        Phase::AskedToRollBack
            | Phase::AutoRollingBack(_)
            | Phase::RollingBack(_)
            | Phase::RolledBack(_)
    ) {
        return None;
    }
    if matches!(
        state.record.health,
        Some(Health::OnTrial(trial, failed))
            if trial == digest
                && failed >= MAX_FAILED_SIGN_INS
                && !contains(&state.record.confirmed, digest)
    ) {
        state.phase = Phase::AutoRollingBack(digest);
        Some(Command::ReadStatus)
    } else {
        None
    }
}

fn sign_in_ended(state: &mut State, digest: Digest, confirmed: bool) -> Option<Command> {
    if confirmed {
        return confirm_session(state, digest);
    }
    if contains(&state.record.confirmed, digest) {
        return None;
    }
    let Some(Health::OnTrial(trial, failed)) = state.record.health else {
        return None;
    };
    if trial != digest {
        return None;
    }
    let next_failed = failed.saturating_add(1);
    state.record.health = Some(Health::OnTrial(digest, next_failed));
    if next_failed >= MAX_FAILED_SIGN_INS
        && !matches!(
            state.phase,
            Phase::AskedToRollBack
                | Phase::AutoRollingBack(_)
                | Phase::RollingBack(_)
                | Phase::RolledBack(_)
        )
    {
        state.phase = Phase::AutoRollingBack(digest);
        Some(Command::ReadStatus)
    } else {
        None
    }
}

fn confirm_session(state: &mut State, digest: Digest) -> Option<Command> {
    if let Some(status) = state.status
        && status.booted != digest
    {
        return None;
    }
    state.record.health = Some(Health::Confirmed(digest));
    remember(&mut state.record.confirmed, digest);
    if state.phase == Phase::AutoRollingBack(digest) {
        state.phase = Phase::Idle;
    }
    if let Some(failed_digest) = state.record.pending_rollback_notice {
        state.record.pending_rollback_notice = None;
        if failed_digest != digest {
            return Some(Command::NotifyRolledBack(failed_digest));
        }
    }
    None
}

/// Updates the persisted boot-health state when deployment `booted` is observed running.
/// Pre-trial records (`health: None`) treat the running image as `Confirmed`.
/// Any previously confirmed image returns straight to `Confirmed` and is never put back on trial.
fn observe_booted(record: &mut Record, booted: Digest) {
    match record.health {
        None => {
            record.health = Some(Health::Confirmed(booted));
            remember(&mut record.confirmed, booted);
        }
        Some(_) if contains(&record.confirmed, booted) => {
            record.health = Some(Health::Confirmed(booted));
        }
        Some(Health::OnTrial(d, _)) if d == booted => {}
        Some(Health::Confirmed(d)) if d == booted => {
            remember(&mut record.confirmed, booted);
        }
        Some(Health::OnTrial(_, _) | Health::Confirmed(_)) => {
            record.health = Some(Health::OnTrial(booted, 0));
        }
    }
}

fn is_confirmed(state: &State, booted: Digest) -> bool {
    matches!(state.record.health, Some(Health::Confirmed(d)) if d == booted)
}

fn tick(state: &mut State, conditions: Conditions) -> Option<Command> {
    match state.phase {
        Phase::Idle | Phase::AwaitingFirstBoot(_) | Phase::RolledBack(_) | Phase::Failed(_) => {
            if welcome(conditions) {
                state.phase = Phase::Checking;
                Some(Command::ReadStatus)
            } else {
                None
            }
        }
        Phase::Checking
        | Phase::Downloading(_)
        | Phase::Verifying(_)
        | Phase::Ready(_)
        | Phase::Staging(_)
        | Phase::AskedToRollBack
        | Phase::AutoRollingBack(_)
        | Phase::RollingBack(_) => None,
    }
}

fn read(state: &mut State, status: Status) -> Option<Command> {
    state.status = Some(status);
    observe_booted(&mut state.record, status.booted);
    // Staging would undo a queued rollback, and the image being left is not wanted again.
    if status.rollback_queued {
        reject(&mut state.record, status.booted);
        state.phase = Phase::RolledBack(status.booted);
        return None;
    }
    match state.phase {
        Phase::Checking => {
            if status.policy_enforced && is_confirmed(state, status.booted) {
                Some(Command::QueryRegistry)
            } else {
                rest(state)
            }
        }
        Phase::Ready(digest) => {
            if !status.policy_enforced
                || !is_confirmed(state, status.booted)
                || digest == status.booted
                || blocked(state, digest)
            {
                rest(state)
            } else if status.staged == Some(digest) {
                announce(state, digest)
            } else {
                state.phase = Phase::Staging(digest);
                Some(Command::Stage(digest))
            }
        }
        Phase::AskedToRollBack => {
            if status.rollback.is_some() {
                reject(&mut state.record, status.booted);
                state.phase = Phase::RollingBack(status.booted);
                Some(Command::RollBack)
            } else {
                rest(state)
            }
        }
        Phase::AutoRollingBack(expected) => {
            let still_failed_trial = matches!(
                state.record.health,
                Some(Health::OnTrial(d, failed))
                    if d == status.booted && d == expected && failed >= MAX_FAILED_SIGN_INS
            );
            if still_failed_trial
                && !contains(&state.record.confirmed, status.booted)
                && status.rollback.is_some()
            {
                reject(&mut state.record, status.booted);
                state.record.pending_rollback_notice = Some(status.booted);
                state.phase = Phase::RollingBack(status.booted);
                Some(Command::RollBack)
            } else {
                rest(state)
            }
        }
        Phase::Staging(digest) => {
            if status.staged == Some(digest) {
                announce(state, digest)
            } else {
                None
            }
        }
        Phase::Idle | Phase::AwaitingFirstBoot(_) | Phase::RolledBack(_) | Phase::Failed(_) => {
            rest(state)
        }
        // A reading that says nothing is queued may be older than the rollback command.
        Phase::Downloading(_) | Phase::Verifying(_) | Phase::RollingBack(_) => None,
    }
}

fn published(state: &mut State, digest: Digest) -> Option<Command> {
    if state.phase != Phase::Checking {
        return None;
    }
    let status = state.status?;
    if status.staged == Some(digest) {
        announce(state, digest)
    } else if !status.policy_enforced
        || status.rollback_queued
        || !is_confirmed(state, status.booted)
        || digest == status.booted
        || blocked(state, digest)
    {
        rest(state)
    } else {
        state.phase = Phase::Downloading(digest);
        Some(Command::Fetch(digest))
    }
}

/// Whether an image must not be offered: rolled back from, or kept as the previous system.
fn blocked(state: &State, digest: Digest) -> bool {
    if state.record.asked == Some(digest) {
        return false;
    }
    let previous = match state.status {
        Some(status) => status.rollback == Some(digest),
        None => false,
    };
    previous || contains(&state.record.rejected, digest)
}

/// Nothing more to do: show what is staged, if anything, and announce it if nobody did.
fn rest(state: &mut State) -> Option<Command> {
    let staged = match state.status {
        Some(status) => status.staged,
        None => None,
    };
    if let Some(digest) = staged {
        announce(state, digest)
    } else {
        state.phase = Phase::Idle;
        None
    }
}

fn announce(state: &mut State, digest: Digest) -> Option<Command> {
    state.phase = Phase::AwaitingFirstBoot(digest);
    if contains(&state.record.notified, digest) {
        None
    } else {
        state.record.notified.push(digest);
        Some(Command::Notify(digest))
    }
}

fn stop(state: &mut State) {
    state.phase = match state.phase {
        Phase::Downloading(digest)
        | Phase::Verifying(digest)
        | Phase::Ready(digest)
        | Phase::Staging(digest) => Phase::Failed(digest),
        Phase::Checking | Phase::AskedToRollBack | Phase::AutoRollingBack(_) => Phase::Idle,
        phase @ (Phase::Idle
        | Phase::AwaitingFirstBoot(_)
        | Phase::RollingBack(_)
        | Phase::RolledBack(_)
        | Phase::Failed(_)) => phase,
    };
}

fn remember(digests: &mut Vec<Digest>, digest: Digest) {
    if !contains(digests, digest) {
        digests.push(digest);
    }
}

fn reject(record: &mut Record, digest: Digest) {
    if record.asked == Some(digest) {
        record.asked = None;
    }
    if !contains(&record.rejected, digest) {
        record.rejected.push(digest);
    }
}

fn contains(digests: &[Digest], digest: Digest) -> bool {
    let mut i = 0;
    while i < digests.len() {
        if digests.get(i) == Some(&digest) {
            return true;
        }
        i = i.saturating_add(1);
    }
    false
}

fn forget(digests: &mut Vec<Digest>, digest: Digest) {
    let mut i = 0;
    while i < digests.len() {
        if digests.get(i) == Some(&digest) {
            digests.remove(i);
        } else {
            i = i.saturating_add(1);
        }
    }
}
