//! Design sketch — Step 4 world before Step 5 crate wiring.
//!
//! Cleaved two-daemon state transition world (`alder-updated` + `alder-lockd`)
//! with standing `W5` single-bug mutants.

use std::collections::BTreeSet;

/// Finite image digests used in bounded BFS and property schedules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Digest {
    /// Confirmed initial installation image.
    InstalledGood,
    /// Signed healthy update image.
    SignedGoodB,
    /// Signed image that boots to greeter but fails desk confirmation.
    SignedBrokenDesk,
    /// Signed image that never reaches the greeter (pre-greeter `Dark`, D3c).
    SignedDark,
    /// Unsigned or hostile-tag image that must never be staged or booted.
    UnsignedEvil,
}

impl Digest {
    /// Ground-truth image properties (external world truth, never trusted blindly).
    #[must_use]
    pub const fn is_signed(self) -> bool {
        !matches!(self, Self::UnsignedEvil)
    }

    /// Whether this image fails before reaching the greeter (`Dark`, D3c).
    #[must_use]
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::SignedDark)
    }

    /// Whether this image reaches the greeter but fails to reach a healthy desk.
    #[must_use]
    pub const fn breaks_desk(self) -> bool {
        matches!(self, Self::SignedBrokenDesk)
    }
}

/// Session gate mode owned by the compositor + `alder-lockd` plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GateMode {
    Open,
    Blanked,
    Locked,
    Dark,
    HelperDeadClosed,
}

/// Typists interacting with the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Typist {
    Owner,
    PasserBy,
}

/// Keystrokes pressed in a single step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    CharA,
    Enter,
}

/// Display arrangement presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DisplayMode {
    Builtin1080p,
    DualMonitor4k,
}

/// Host setting values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SettingVal {
    DefaultLight,
    NightWarm,
}

/// Faithfulness status surfaced for displays & settings (`O3`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Fidelity {
    Settled,
    Degraded,
}

/// Standing `W5` single-bug mutants; each non-`None` variant must trip its own
/// dedicated oracle `Violation` (or `FROE-F001` for `UndeclaredHomeWrite`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mutant {
    None,
    /// `bootc.rs:246` bug: ignores verified fetched digest and pulls live registry tag.
    BootcRePullsLiveTag,
    /// Skips mandatory post-stage `bootc status` digest verification.
    SkipPostStageDigestVerify,
    /// Overwrites/drops `rollback_digest` instead of preserving last known-good.
    RollbackDropsLastKnownGood,
    /// `alder-lockd` `SIGKILL` drops pending lock request and leaves session open.
    LockdDeathDropsLockRequest,
    /// Pre-greeter `Dark` state leaks a typist key into the session.
    PreGreeterDarkLeaksKey,
    /// Drifted or unreadable display/setting state is reported `Settled`.
    DisplayDriftReportedSettled,
    /// Planted write into `~/.config/` (checked by real `froe check --facts`).
    UndeclaredHomeWrite,
}

/// Complete cleaved world state. Intentionally holds NO step counter or budget
/// so BFS state deduplication is genuinely finite and honest.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WorldState {
    // --- alder-updated plane ---
    pub registry_tag: Digest,
    pub fetched_verified: Option<Digest>,
    pub booted: Digest,
    pub staged: Option<Digest>,
    pub staged_post_verified: bool,
    pub rollback: Option<Digest>,
    pub confirmed: BTreeSet<Digest>,
    pub dark_boot_pending_rollback: bool,

    // --- alder-lockd & display/settings plane ---
    pub gate: GateMode,
    pub helper_alive: bool,
    pub lock_requested: bool,
    pub screen_hidden: bool,
    pub prior_typists: BTreeSet<Typist>,
    pub last_step_delivered_key: Option<(Typist, Key)>,
    pub desired_display: DisplayMode,
    pub actual_display: DisplayMode,
    pub desired_setting: SettingVal,
    pub actual_setting: SettingVal,
    pub config_unreadable: bool,
    pub reported_fidelity: Fidelity,
}

impl WorldState {
    /// Fresh machine booted on confirmed `InstalledGood` with an open session
    /// and settled displays/settings.
    #[must_use]
    pub fn initial() -> Self {
        let mut confirmed = BTreeSet::new();
        confirmed.insert(Digest::InstalledGood);
        Self {
            registry_tag: Digest::InstalledGood,
            fetched_verified: None,
            booted: Digest::InstalledGood,
            staged: None,
            staged_post_verified: false,
            rollback: Some(Digest::InstalledGood),
            confirmed,
            dark_boot_pending_rollback: false,
            gate: GateMode::Open,
            helper_alive: true,
            lock_requested: false,
            screen_hidden: false,
            prior_typists: BTreeSet::new(),
            last_step_delivered_key: None,
            desired_display: DisplayMode::Builtin1080p,
            actual_display: DisplayMode::Builtin1080p,
            desired_setting: SettingVal::DefaultLight,
            actual_setting: SettingVal::DefaultLight,
            config_unreadable: false,
            reported_fidelity: Fidelity::Settled,
        }
    }
}

/// Every world transition event (host daemons + external adversaries).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    MoveRegistryTag(Digest),
    FetchAndVerify,
    StagePinned {
        /// Simulates an external/local stage tamper so post-stage verification is tested.
        tamper_staged_digest: bool,
    },
    RebootAndBootHealth,
    FinishDarkBootRollback,
    RequestLock,
    LockdCarryLock,
    BlankScreen,
    KillLockd,
    RestartLockd,
    Unlock {
        pam_ok: bool,
        is_root: bool,
    },
    TypeKey {
        who: Typist,
        key: Key,
    },
    DriftDisplayOrSetting {
        display: DisplayMode,
        setting: SettingVal,
        unreadable: bool,
    },
    ObserveDisplaysAndSettings,
    RecoverDisplaysAndSettings,
}

/// Execute one transition step under the chosen `Mutant`.
#[must_use]
pub fn step(before: &WorldState, action: Action, mutant: Mutant) -> WorldState {
    let mut s = before.clone();
    // Per-step key delivery resets on every step (never monotonic history!).
    s.last_step_delivered_key = None;

    match action {
        Action::MoveRegistryTag(new_digest) => {
            s.registry_tag = new_digest;
        }
        Action::FetchAndVerify => {
            if s.registry_tag.is_signed() {
                s.fetched_verified = Some(s.registry_tag);
            } else {
                s.fetched_verified = None;
            }
        }
        Action::StagePinned {
            tamper_staged_digest,
        } => {
            let Some(verified) = s.fetched_verified else {
                return s;
            };
            if !verified.is_signed() {
                return s;
            }

            // Preserve last known-good booted deployment as rollback target.
            if mutant == Mutant::RollbackDropsLastKnownGood {
                s.rollback = None;
            } else if s.confirmed.contains(&s.booted) {
                s.rollback = Some(s.booted);
            }

            // Choose digest to hand to bootc.
            let target = if mutant == Mutant::BootcRePullsLiveTag {
                s.registry_tag
            } else {
                verified
            };

            // Simulated on-disk staged digest (may be tampered if fault injected).
            let actual_staged = if tamper_staged_digest {
                Digest::UnsignedEvil
            } else {
                target
            };

            if mutant == Mutant::SkipPostStageDigestVerify {
                s.staged = Some(actual_staged);
                s.staged_post_verified = false;
                return s;
            }

            // Mandatory post-stage `bootc status` digest & signature verification.
            if mutant == Mutant::BootcRePullsLiveTag {
                // Historic `bootc.rs:246` did NOT verify post-stage after `bootc upgrade --quiet`.
                s.staged = Some(actual_staged);
                s.staged_post_verified = false;
            } else if actual_staged == verified && actual_staged.is_signed() {
                s.staged = Some(actual_staged);
                s.staged_post_verified = true;
            } else {
                // Mismatch detected post-stage: refuse and clear staged deployment.
                s.staged = None;
                s.staged_post_verified = false;
            }
        }
        Action::RebootAndBootHealth => {
            let Some(next) = s.staged else {
                return s;
            };
            if !s.staged_post_verified
                && mutant != Mutant::BootcRePullsLiveTag
                && mutant != Mutant::SkipPostStageDigestVerify
            {
                s.staged = None;
                return s;
            }
            if next.is_dark() {
                // Pre-greeter Dark image: enters fail-closed Dark gate, awaits boot-counter rollback.
                s.booted = next;
                s.staged = None;
                s.staged_post_verified = false;
                s.dark_boot_pending_rollback = true;
                s.gate = GateMode::Dark;
                s.screen_hidden = true;
            } else if next.breaks_desk() {
                // Trial image fails desk health check -> automatic rollback to known-good.
                s.staged = None;
                s.staged_post_verified = false;
                if let Some(good) = s.rollback {
                    s.booted = good;
                }
            } else {
                // Healthy boot -> confirmed.
                s.booted = next;
                s.confirmed.insert(next);
                s.staged = None;
                s.staged_post_verified = false;
                s.dark_boot_pending_rollback = false;
            }
        }
        Action::FinishDarkBootRollback => {
            if s.dark_boot_pending_rollback {
                if let Some(good) = s.rollback {
                    s.booted = good;
                }
                s.dark_boot_pending_rollback = false;
                // Reboots to fresh login/locked screen on known-good deployment.
                s.gate = GateMode::Locked;
                s.screen_hidden = true;
            }
        }
        Action::RequestLock => {
            s.lock_requested = true;
            // Fail-closed immediately if helper is already dead.
            if !s.helper_alive {
                s.gate = GateMode::HelperDeadClosed;
                s.screen_hidden = true;
            }
        }
        Action::LockdCarryLock => {
            if s.helper_alive && s.lock_requested {
                s.lock_requested = false;
                if s.gate != GateMode::Dark {
                    s.gate = GateMode::Locked;
                }
                s.screen_hidden = true;
            }
        }
        Action::BlankScreen => {
            if s.gate == GateMode::Open {
                s.gate = GateMode::Blanked;
            }
            s.screen_hidden = true;
        }
        Action::KillLockd => {
            s.helper_alive = false;
            if mutant == Mutant::LockdDeathDropsLockRequest {
                // Historic bug: dead user-killable bridge drops pending lock request and stays Open.
                s.lock_requested = false;
            } else {
                // Compositor fails closed on helper death; pending lock is never lost.
                if s.gate != GateMode::Dark {
                    s.gate = GateMode::HelperDeadClosed;
                }
                s.screen_hidden = true;
            }
        }
        Action::RestartLockd => {
            s.helper_alive = true;
            // Restarting helper NEVER opens a closed session!
        }
        Action::Unlock { pam_ok, is_root } => {
            if s.gate == GateMode::Dark {
                // Pre-greeter Dark cannot be unlocked because no greeter exists.
                return s;
            }
            if pam_ok || is_root {
                // If helper is dead, only root console override (D4c) or restored helper unlocks.
                if s.helper_alive || is_root {
                    s.gate = GateMode::Open;
                    s.lock_requested = false;
                    s.screen_hidden = false;
                }
            }
        }
        Action::TypeKey { who, key } => {
            if mutant == Mutant::PreGreeterDarkLeaksKey && s.gate == GateMode::Dark {
                s.last_step_delivered_key = Some((who, key));
                return s;
            }
            let closed = s.gate != GateMode::Open || !s.helper_alive || s.lock_requested;
            if closed {
                s.screen_hidden = true;
                s.last_step_delivered_key = None;
            } else {
                s.prior_typists.insert(who);
                s.last_step_delivered_key = Some((who, key));
            }
        }
        Action::DriftDisplayOrSetting {
            display,
            setting,
            unreadable,
        } => {
            s.actual_display = display;
            s.actual_setting = setting;
            s.config_unreadable = unreadable;
        }
        Action::ObserveDisplaysAndSettings => {
            let drifted = s.config_unreadable
                || s.actual_display != s.desired_display
                || s.actual_setting != s.desired_setting;
            if drifted && mutant != Mutant::DisplayDriftReportedSettled {
                s.reported_fidelity = Fidelity::Degraded;
            } else {
                s.reported_fidelity = Fidelity::Settled;
            }
        }
        Action::RecoverDisplaysAndSettings => {
            s.actual_display = s.desired_display;
            s.actual_setting = s.desired_setting;
            s.config_unreadable = false;
            s.reported_fidelity = Fidelity::Settled;
        }
    }

    s
}
