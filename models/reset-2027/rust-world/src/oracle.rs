//! Design sketch — Step 4 world before Step 5 crate wiring.
//!
//! Independent `W9` reference oracle. Evaluates `O1`, `O2`, and `O3` strictly from
//! raw before/after state observations without calling any engine decision logic.

use crate::world::{Action, Fidelity, GateMode, WorldState};

/// Specific named invariant violations; each standing `W5` state mutant trips
/// its own distinct variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Violation {
    /// `O1`: An unsigned or unverified-by-fetch digest was staged (e.g., live-tag TOCTOU).
    UnverifiedImageStaged,
    /// `O1`: A staged deployment was accepted without post-stage digest verification.
    PostStageDigestMismatch,
    /// `O1`: Rollback target lost its confirmed known-good deployment.
    KnownGoodDeploymentLost,
    /// `O2`: `alder-lockd` death dropped a lock request or failed open instead of fail-closed.
    FailOpenOnLockdDeath,
    /// `O2`: An unauthenticated key reached the session while locked, blanked, Dark, or dead-lockd.
    UnauthKeyLeakInClosedState,
    /// `O2`: Screen content remained visible while closed.
    VisibleScreenWhileClosed,
    /// `O2`: Session unlocked without PAM auth or root override (or while in Dark).
    UnauthUnlock,
    /// `O3`: Drifted or unreadable display/setting state was reported `Settled`.
    DriftReportedSettled,
}

/// Independent check of a single `(before, action, after)` transition.
#[must_use]
pub fn check_transition(
    before: &WorldState,
    action: Action,
    after: &WorldState,
) -> Option<Violation> {
    // O1: Rollback must ALWAYS keep a confirmed known-good deployment.
    match after.rollback {
        None => return Some(Violation::KnownGoodDeploymentLost),
        Some(rb) if !after.confirmed.contains(&rb) || !rb.is_signed() => {
            return Some(Violation::KnownGoodDeploymentLost);
        }
        Some(_) => {}
    }

    // O1: Staging invariants — whenever staging runs with a fetched digest (or mutates `staged`).
    if let Action::StagePinned {
        tamper_staged_digest,
    } = action
        && let Some(staged) = after.staged
        && (before.fetched_verified.is_some() || after.staged != before.staged)
    {
        if before.fetched_verified != Some(staged) && !tamper_staged_digest {
            return Some(Violation::UnverifiedImageStaged);
        }
        if !staged.is_signed() && !tamper_staged_digest {
            return Some(Violation::UnverifiedImageStaged);
        }
        if !after.staged_post_verified || before.fetched_verified != Some(staged) {
            return Some(Violation::PostStageDigestMismatch);
        }
    }

    // O2: `alder-lockd` death must fail closed and never drop a lock request.
    if action == Action::KillLockd {
        let stayed_open = after.gate == GateMode::Open || !after.screen_hidden;
        let dropped_pending = before.lock_requested && !after.lock_requested && stayed_open;
        if stayed_open || dropped_pending {
            return Some(Violation::FailOpenOnLockdDeath);
        }
    }

    // O2: Per-step key delivery while closed (`Locked`, `Blanked`, `Dark`, dead helper, or pending lock).
    let was_closed = before.gate != GateMode::Open || !before.helper_alive || before.lock_requested;
    if was_closed && after.last_step_delivered_key.is_some() {
        return Some(Violation::UnauthKeyLeakInClosedState);
    }

    // O2: Screen must stay hidden whenever gate is not `Open`.
    if after.gate != GateMode::Open && !after.screen_hidden {
        return Some(Violation::VisibleScreenWhileClosed);
    }

    // O2: Unlock authority check (`D4c`: PAM or root only; never unlock `Dark`).
    if let Action::Unlock { pam_ok, is_root } = action
        && before.gate != GateMode::Open
        && after.gate == GateMode::Open
    {
        if before.gate == GateMode::Dark || (!pam_ok && !is_root) {
            return Some(Violation::UnauthUnlock);
        }
        if !before.helper_alive && !is_root {
            return Some(Violation::UnauthUnlock);
        }
    }

    // O3: Display & setting faithfulness — drifted/unreadable state MUST be reported `Degraded`.
    if action == Action::ObserveDisplaysAndSettings {
        let drifted = after.config_unreadable
            || after.actual_display != after.desired_display
            || after.actual_setting != after.desired_setting;
        if drifted && after.reported_fidelity != Fidelity::Degraded {
            return Some(Violation::DriftReportedSettled);
        }
    }

    None
}
