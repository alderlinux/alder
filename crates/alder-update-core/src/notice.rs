//! Reconciling the "Update ready" notification against live deployments (Claim U8, #1430).
//!
//! Pure state machine: given the currently displayed notification (if any), the set of digests
//! already announced or already booted into, and a live [`BootcStatus`], decides whether to
//! show, replace, keep, or clear the notification. Once the machine boots into digest `d`,
//! any active notification for `d` is cleared immediately and `d` is never announced again.

use alder_domain::ImageDigest;

use crate::status::{BootcStatus, Deployment};

/// The notification currently shown (or persisted from before a restart).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveNotice {
    /// The staged deployment digest this notice announced.
    pub digest: ImageDigest,
    /// The opaque notification identifier returned by `org.freedesktop.Notifications` (`0` if none).
    pub id: u32,
}

/// What the session notifier must do after reconciling against [`BootcStatus`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoticeAction {
    /// Nothing to change.
    None,
    /// Show a new notification for `deployment`, replacing `replaces_id` if non-zero.
    Show {
        /// The staged deployment to announce.
        deployment: Deployment,
        /// An existing notification id to replace, or `0` for a new notification.
        replaces_id: u32,
    },
    /// Dismiss a stale notification (for example after booting into its digest or queuing a
    /// rollback).
    Clear(ActiveNotice),
}

/// Pure state of the session's "Update ready" notification across status updates and reboots.
#[tauten::persisted]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoticeState {
    active: Option<ActiveNotice>,
    suppressed: Vec<ImageDigest>,
}

impl NoticeState {
    /// Fresh state with no active notification and no history.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            active: None,
            suppressed: Vec::new(),
        }
    }

    /// Resumes from persisted session state (for example across a reboot or session restart).
    #[must_use]
    pub const fn resume(active: Option<ActiveNotice>, suppressed: Vec<ImageDigest>) -> Self {
        Self { active, suppressed }
    }

    /// The currently active notification, if any.
    #[must_use]
    pub const fn active(&self) -> Option<&ActiveNotice> {
        self.active.as_ref()
    }

    /// Digests that have already been announced or booted into and must not be announced again.
    #[must_use]
    pub fn suppressed(&self) -> &[ImageDigest] {
        &self.suppressed
    }

    /// Records the notification id returned by `org.freedesktop.Notifications` for `digest`.
    pub fn mark_shown(&mut self, digest: ImageDigest, id: u32) {
        self.suppress(digest.clone());
        self.active = Some(ActiveNotice { digest, id });
    }

    /// Records that the notification `id` was closed (by the user or the server).
    ///
    /// Its digest remains suppressed so closing a notification never causes it to reappear.
    pub fn mark_closed(&mut self, id: u32) {
        if self.active.as_ref().is_some_and(|a| a.id == id) {
            self.active = None;
        }
    }

    /// Reconciles the notification state against a fresh [`BootcStatus`] reading.
    ///
    /// Claim U8 (`no_stale_ready_notice`, #1430):
    /// - The booted digest is always recorded as suppressed and is never announced again.
    /// - If a notice is active for the booted digest (or any digest no longer staged, or while a
    ///   rollback is queued), it is cleared immediately via [`NoticeAction::Clear`].
    /// - A staged digest different from `booted` (with no rollback queued) is announced at most
    ///   once via [`NoticeAction::Show`].
    pub fn reconcile(&mut self, status: &BootcStatus) -> NoticeAction {
        self.suppress(status.booted.digest.clone());

        let ready = status.staged_ready();
        match (ready, self.active.clone()) {
            (Some(dep), Some(active)) if active.digest == dep.digest => NoticeAction::None,
            (Some(dep), Some(active)) => {
                if self.is_suppressed(&dep.digest) {
                    self.active = None;
                    NoticeAction::Clear(active)
                } else {
                    self.suppress(dep.digest.clone());
                    self.active = Some(ActiveNotice {
                        digest: dep.digest.clone(),
                        id: active.id,
                    });
                    NoticeAction::Show {
                        deployment: dep.clone(),
                        replaces_id: active.id,
                    }
                }
            }
            (Some(dep), None) => {
                if self.is_suppressed(&dep.digest) {
                    NoticeAction::None
                } else {
                    self.suppress(dep.digest.clone());
                    self.active = Some(ActiveNotice {
                        digest: dep.digest.clone(),
                        id: 0,
                    });
                    NoticeAction::Show {
                        deployment: dep.clone(),
                        replaces_id: 0,
                    }
                }
            }
            (None, Some(active)) => {
                self.active = None;
                NoticeAction::Clear(active)
            }
            (None, None) => NoticeAction::None,
        }
    }

    fn is_suppressed(&self, digest: &ImageDigest) -> bool {
        self.suppressed.contains(digest)
    }

    fn suppress(&mut self, digest: ImageDigest) {
        if !self.is_suppressed(&digest) {
            self.suppressed.push(digest);
        }
    }
}
