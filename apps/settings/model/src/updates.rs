//! System Updates (`#1547`, `#1365`, `#1366`, RFC `#1517`, `m2-1-system-updates.png`).
//!
//! Pure state machine, [`UpdatesPort`] contract + [`FakeUpdatesPort`] test double, and view
//! projection (`effects = []`). Live `dev.alderlinux.Update1` D-Bus calls, background layer
//! probes (Flatpak, native VS Code, `fwupd`), and preference storage happen in `alder-settings`
//! and arrive here as [`UpdatesEvent`] values.
//!
//! Safety invariants:
//! - Firmware updates are **never** auto-flashed (RFC `#1517`, claim U9): background snapshots and
//!   checks never emit [`UpdatesCommand::UpdateFirmware`]. Only an explicit user confirmation of
//!   the firmware dialog emits it.
//! - Rollbacks always require explicit user confirmation via a [`Confirm`] dialog naming both the
//!   running and target versions, and stating that the system and `/etc` are undone while home,
//!   apps, and groves are not undone.

use std::collections::BTreeMap;

use alder_view::{Action, ActionId, Confirm, Emphasis, IconName, Label, Text, Tone, ViewError};

/// The image channel the machine tracks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Channel {
    /// Verified monthly releases and security deltas.
    #[default]
    Stable,
    /// Earlier builds for testing upcoming changes.
    Testing,
}

impl Channel {
    /// Every channel, in the order the segmented control draws them.
    pub const ALL: [Self; 2] = [Self::Stable, Self::Testing];

    /// Identifier stored in `updates.toml`.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Testing => "testing",
        }
    }

    /// Visible button label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Stable => "Stable",
            Self::Testing => "Testing",
        }
    }

    /// Subtitle describing the selected channel.
    pub const fn detail(self) -> &'static str {
        match self {
            Self::Stable => "Stable receives verified monthly images and security deltas.",
            Self::Testing => "Testing receives earlier builds before they reach Stable.",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        match word.trim() {
            "stable" => Some(Self::Stable),
            "testing" => Some(Self::Testing),
            _ => None,
        }
    }
}

/// How Core OS updates are prepared in the background.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpdatePolicy {
    /// Download, verify, and stage silently while idle; apply on next restart.
    #[default]
    Automatic,
    /// Check in the background and let you choose when to download.
    Notify,
    /// Only check and stage when you ask.
    Manual,
}

impl UpdatePolicy {
    /// Every policy, in the order the segmented control draws them.
    pub const ALL: [Self; 3] = [Self::Automatic, Self::Notify, Self::Manual];

    /// Identifier stored in `updates.toml`.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Notify => "notify",
            Self::Manual => "manual",
        }
    }

    /// Visible button label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Notify => "Notify",
            Self::Manual => "Manual",
        }
    }

    /// Subtitle describing the selected policy.
    pub const fn detail(self) -> &'static str {
        match self {
            Self::Automatic => "Stage updates quietly while idle; never interrupts active work.",
            Self::Notify => "Check quietly in the background and wait for you to download.",
            Self::Manual => "Only check for updates when you click Check now.",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        match word.trim() {
            "automatic" => Some(Self::Automatic),
            "notify" => Some(Self::Notify),
            "manual" => Some(Self::Manual),
            _ => None,
        }
    }
}

/// User update preferences persisted in `~/.config/alder/updates.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    /// Release channel (`Stable` or `Testing`).
    pub channel: Channel,
    /// Background update policy (`Automatic`, `Notify`, or `Manual`).
    pub policy: UpdatePolicy,
    /// Wait for unmetered Wi-Fi or wired Ethernet before downloading.
    pub pause_on_metered: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            channel: Channel::Stable,
            policy: UpdatePolicy::Automatic,
            pause_on_metered: true,
        }
    }
}

/// Parses plain-text `updates.toml` preferences, keeping defaults for missing or unknown fields.
pub fn parse_preferences(text: &str) -> Preferences {
    let mut prefs = Preferences::default();
    for line in text.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        let Some((key, raw_value)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = raw_value.trim().trim_matches(['"', '\'']);
        match key {
            "channel" => {
                if let Some(channel) = Channel::from_word(value) {
                    prefs.channel = channel;
                }
            }
            "policy" => {
                if let Some(policy) = UpdatePolicy::from_word(value) {
                    prefs.policy = policy;
                }
            }
            "pause_on_metered" => match value {
                "true" => prefs.pause_on_metered = true,
                "false" => prefs.pause_on_metered = false,
                _ => {}
            },
            _ => {}
        }
    }
    prefs
}

/// Formats preferences as plain-text `updates.toml`.
pub fn format_preferences(prefs: &Preferences) -> String {
    format!(
        "# Alder System Updates preferences\nchannel = \"{}\"\npolicy = \"{}\"\npause_on_metered = {}\n",
        prefs.channel.id(),
        prefs.policy.id(),
        prefs.pause_on_metered,
    )
}

/// One highlight in "What's new" for a staged release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Highlight {
    /// Symbolic icon name in the Alder icon theme.
    pub icon: String,
    /// Headline for the highlight.
    pub title: String,
    /// One-line explanation.
    pub detail: String,
    /// Monospace category tag (e.g. `"materials"`, `"groves"`).
    pub tag: String,
}

/// Which A/B slot a deployment occupies on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeploymentRole {
    /// Staged for the next restart.
    Next,
    /// Currently booted.
    Running,
    /// Kept fallback image that can be rolled back to.
    Previous,
}

/// One `bootc` deployment on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeploymentEntry {
    /// Slot role.
    pub role: DeploymentRole,
    /// Human-readable release version (e.g. `"26.12.1"`).
    pub version: String,
    /// Shortened image digest (e.g. `"sha256:9c4e18f"`).
    pub digest: String,
    /// Status summary line.
    pub summary: String,
    /// Secondary monospace metadata after the digest (e.g. `"verified signature"`).
    pub meta: String,
    /// Whether this row offers the `Roll back…` action.
    pub can_rollback: bool,
}

/// Quiet summary for a silently auto-updated layer (Flatpak apps, native VS Code).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerSummary {
    /// Short quiet status string (e.g. `"14 apps, all up to date"`).
    pub status: String,
}

/// Status of `fwupd` firmware updates (RFC `#1517`: background metadata refresh, explicit click).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FirmwareSummary {
    /// Number of pending firmware updates waiting for user confirmation.
    pub pending_count: u32,
    /// Quiet summary or pending description.
    pub status: String,
    /// Device / release label for confirmation copy when an update is pending.
    pub device: Option<String>,
}

/// Background layer summaries shown quietly alongside Core OS updates (RFC `#1517`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerStatus {
    /// Flatpak apps managed via Bazaar / `alder-flatpak-update.timer`.
    pub flatpak: LayerSummary,
    /// Native VS Code managed via `alder-vscode-update.timer`.
    pub vscode: LayerSummary,
    /// Device firmware managed via `fwupd` (explicit click only).
    pub firmware: FirmwareSummary,
}

impl Default for LayerStatus {
    fn default() -> Self {
        Self {
            flatpak: LayerSummary {
                status: "Updated automatically".to_owned(),
            },
            vscode: LayerSummary {
                status: "Not installed".to_owned(),
            },
            firmware: FirmwareSummary {
                pending_count: 0,
                status: "All device firmware is up to date".to_owned(),
                device: None,
            },
        }
    }
}

/// Top-level Core OS update status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusKind {
    /// A verified image is staged and ready to apply on next restart.
    Staged {
        /// Version ready to boot into.
        version: String,
        /// Digest of the staged image.
        digest: String,
        /// Calm description (e.g. verified delta size and next-restart note).
        detail: String,
        /// Optional release highlights.
        highlights: Vec<Highlight>,
    },
    /// A rollback has been queued and will apply on next restart.
    RollbackQueued {
        /// Version that will boot next.
        version: String,
        /// Digest of the rollback image.
        digest: String,
    },
    /// The running deployment is current.
    UpToDate {
        /// Running version.
        version: String,
        /// Calm explanation.
        detail: String,
    },
    /// Currently checking the registry and local deployments.
    Checking,
    /// The last check or status read failed.
    Error {
        /// Human-readable error explanation.
        message: String,
    },
}

/// Full snapshot reported by the edge adapter or a fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdatesSnapshot {
    /// Hero card status.
    pub status: StatusKind,
    /// Timestamp line for the header (e.g. `"Last checked today at 07:02"`).
    pub last_checked: Option<String>,
    /// `bootc` A/B deployments on this computer.
    pub deployments: Vec<DeploymentEntry>,
    /// Quiet summaries for Flatpak, VS Code, and Firmware.
    pub layers: LayerStatus,
}

/// Which confirmation dialog is currently open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingConfirm {
    /// Confirming a rollback to the previous `bootc` deployment.
    Rollback {
        /// Currently running version being left.
        running_version: String,
        /// Previous deployment version to roll back to.
        target_version: String,
        /// Previous deployment digest.
        target_digest: String,
    },
    /// Confirming an explicit user-requested firmware flash (`fwupd`).
    Firmware {
        /// Human-readable summary of what will be flashed.
        summary: String,
    },
}

/// Something that happened on the System Updates page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdatesEvent {
    /// Live or fixture status arrived.
    Snapshot(Box<UpdatesSnapshot>),
    /// Persisted preferences loaded from disk.
    PreferencesLoaded(Preferences),
    /// User clicked "Check now".
    CheckNow,
    /// Checking failed.
    CheckFailed(String),
    /// User clicked "Restart now" to apply a staged update or queued rollback.
    RestartAndUpdate,
    /// User clicked "Roll back…" on the previous deployment row.
    RequestRollback,
    /// User confirmed the rollback dialog.
    ConfirmRollback,
    /// User cancelled or dismissed the active confirmation dialog.
    CancelDialog,
    /// Rollback command succeeded and queued the previous deployment.
    RollbackQueued,
    /// Rollback command failed.
    RollbackFailed(String),
    /// User clicked "Cancel" on a waiting rollback.
    CancelRollback,
    /// Cancelling the queued rollback succeeded (optionally with a fresh snapshot from the service).
    RollbackCancelled(Option<Box<UpdatesSnapshot>>),
    /// Cancelling the queued rollback failed.
    CancelRollbackFailed(String),
    /// User changed the release channel.
    SetChannel(Channel),
    /// User changed the background update policy.
    SetPolicy(UpdatePolicy),
    /// User toggled "Pause on metered connections".
    SetPauseOnMetered(bool),
    /// User clicked "Update firmware…" (opens explicit confirmation dialog).
    RequestFirmwareUpdate,
    /// User confirmed the firmware update dialog.
    ConfirmFirmwareUpdate,
    /// Explicit firmware update finished.
    FirmwareUpdated(Result<String, String>),
}

/// Side effect requested by the System Updates state machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdatesCommand {
    /// Read live deployment status from `dev.alderlinux.Update1`, preferences, and layer summaries.
    Refresh,
    /// Ask `dev.alderlinux.Update1` to check for updates and refresh status.
    CheckNow,
    /// Ask the session to restart (nothing else) to apply the staged update or waiting rollback.
    Restart,
    /// Ask `dev.alderlinux.Update1` to queue a rollback (Polkit-gated, no shell command).
    Rollback,
    /// Ask `dev.alderlinux.Update1` to cancel a waiting rollback (Polkit-gated, no shell command).
    CancelRollback,
    /// Persist updated preferences to `~/.config/alder/updates.toml`.
    SavePreferences(Preferences),
    /// Run explicit user-confirmed `fwupd` firmware update.
    UpdateFirmware,
}

/// The System Updates page's slice of application state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdatesState {
    snapshot: Option<UpdatesSnapshot>,
    preferences: Preferences,
    checking: bool,
    firmware_updating: bool,
    confirm: Option<PendingConfirm>,
    notice: Option<String>,
}

impl UpdatesState {
    /// The active confirmation dialog, if any.
    pub fn pending_confirm(&self) -> Option<&PendingConfirm> {
        self.confirm.as_ref()
    }

    /// The current preferences.
    pub fn preferences(&self) -> Preferences {
        self.preferences
    }

    /// Number of ready OS updates to show on the sidebar badge (`1` when staged, `0` otherwise).
    pub fn waiting_count(&self) -> u32 {
        match self.snapshot.as_ref().map(|s| &s.status) {
            Some(StatusKind::Staged { .. }) => 1,
            _ => 0,
        }
    }

    fn rollback_target(&self) -> Option<(&str, &str)> {
        self.snapshot.as_ref()?.deployments.iter().find_map(|d| {
            (d.role == DeploymentRole::Previous && d.can_rollback)
                .then_some((d.version.as_str(), d.digest.as_str()))
        })
    }

    fn running_version(&self) -> String {
        self.snapshot
            .as_ref()
            .and_then(|s| {
                s.deployments
                    .iter()
                    .find(|d| d.role == DeploymentRole::Running)
                    .map(|d| d.version.clone())
                    .or_else(|| match &s.status {
                        StatusKind::UpToDate { version, .. } => Some(version.clone()),
                        _ => None,
                    })
            })
            .unwrap_or_else(|| "the current version".to_owned())
    }
}

/// Pure transition for the System Updates page.
pub(crate) fn step(state: &mut UpdatesState, event: UpdatesEvent) -> Option<UpdatesCommand> {
    match event {
        UpdatesEvent::Snapshot(snapshot) => {
            state.checking = matches!(snapshot.status, StatusKind::Checking);
            state.snapshot = Some(*snapshot);
            state.notice = None;
            None
        }
        UpdatesEvent::PreferencesLoaded(preferences) => {
            state.preferences = preferences;
            None
        }
        UpdatesEvent::CheckNow => {
            if state.checking {
                return None;
            }
            state.checking = true;
            state.notice = None;
            Some(UpdatesCommand::CheckNow)
        }
        UpdatesEvent::CheckFailed(message) => {
            state.checking = false;
            if let Some(snapshot) = &mut state.snapshot {
                snapshot.status = StatusKind::Error { message };
            } else {
                state.snapshot = Some(UpdatesSnapshot {
                    status: StatusKind::Error { message },
                    last_checked: None,
                    deployments: Vec::new(),
                    layers: LayerStatus::default(),
                });
            }
            None
        }
        UpdatesEvent::RestartAndUpdate => match state.snapshot.as_ref().map(|s| &s.status) {
            Some(StatusKind::Staged { .. } | StatusKind::RollbackQueued { .. }) => {
                Some(UpdatesCommand::Restart)
            }
            _ => None,
        },
        UpdatesEvent::RequestRollback => {
            let (version, digest) = state.rollback_target()?;
            let running_version = state.running_version();
            state.confirm = Some(PendingConfirm::Rollback {
                running_version,
                target_version: version.to_owned(),
                target_digest: digest.to_owned(),
            });
            None
        }
        UpdatesEvent::ConfirmRollback => {
            let Some(PendingConfirm::Rollback { .. }) = state.confirm.take() else {
                return None;
            };
            state.notice = None;
            Some(UpdatesCommand::Rollback)
        }
        UpdatesEvent::CancelDialog => {
            state.confirm = None;
            None
        }
        UpdatesEvent::RollbackQueued => {
            state.confirm = None;
            state.notice = None;
            if let Some(snapshot) = &mut state.snapshot {
                let target = snapshot
                    .deployments
                    .iter()
                    .find(|d| d.role == DeploymentRole::Previous)
                    .map(|d| (d.version.clone(), d.digest.clone()));
                if let Some((version, digest)) = target {
                    snapshot.status = StatusKind::RollbackQueued { version, digest };
                    snapshot
                        .deployments
                        .retain(|d| d.role != DeploymentRole::Next);
                    for dep in &mut snapshot.deployments {
                        if dep.role == DeploymentRole::Previous {
                            dep.can_rollback = false;
                            dep.summary = "Waiting · applies on next restart".to_owned();
                        }
                    }
                }
            }
            None
        }
        UpdatesEvent::RollbackFailed(reason) => {
            state.confirm = None;
            state.notice = Some(format!("Could not queue rollback: {reason}"));
            None
        }
        UpdatesEvent::CancelRollback => match state.snapshot.as_ref().map(|s| &s.status) {
            Some(StatusKind::RollbackQueued { .. }) => {
                state.notice = None;
                Some(UpdatesCommand::CancelRollback)
            }
            _ => None,
        },
        UpdatesEvent::RollbackCancelled(fresh) => {
            state.notice = None;
            if let Some(snapshot) = fresh {
                state.checking = matches!(snapshot.status, StatusKind::Checking);
                state.snapshot = Some(*snapshot);
            } else if let Some(snapshot) = &mut state.snapshot {
                let running = snapshot
                    .deployments
                    .iter()
                    .find(|d| d.role == DeploymentRole::Running)
                    .map(|d| d.version.clone())
                    .unwrap_or_default();
                snapshot.status = StatusKind::UpToDate {
                    version: running,
                    detail: "No update is staged. Checked automatically in the background."
                        .to_owned(),
                };
                for dep in &mut snapshot.deployments {
                    if dep.role == DeploymentRole::Previous {
                        dep.can_rollback = true;
                        dep.summary = "Kept fallback so you can return if needed".to_owned();
                    }
                }
            }
            None
        }
        UpdatesEvent::CancelRollbackFailed(reason) => {
            state.notice = Some(format!("Could not cancel rollback: {reason}"));
            None
        }
        UpdatesEvent::SetChannel(channel) => {
            if state.preferences.channel == channel {
                return None;
            }
            state.preferences.channel = channel;
            Some(UpdatesCommand::SavePreferences(state.preferences))
        }
        UpdatesEvent::SetPolicy(policy) => {
            if state.preferences.policy == policy {
                return None;
            }
            state.preferences.policy = policy;
            Some(UpdatesCommand::SavePreferences(state.preferences))
        }
        UpdatesEvent::SetPauseOnMetered(pause) => {
            if state.preferences.pause_on_metered == pause {
                return None;
            }
            state.preferences.pause_on_metered = pause;
            Some(UpdatesCommand::SavePreferences(state.preferences))
        }
        UpdatesEvent::RequestFirmwareUpdate => {
            if state.firmware_updating {
                return None;
            }
            let fw = &state.snapshot.as_ref()?.layers.firmware;
            if fw.pending_count == 0 {
                return None;
            }
            let summary = fw.device.clone().unwrap_or_else(|| {
                if fw.pending_count == 1 {
                    "1 pending firmware update".to_owned()
                } else {
                    format!("{} pending firmware updates", fw.pending_count)
                }
            });
            state.confirm = Some(PendingConfirm::Firmware { summary });
            None
        }
        UpdatesEvent::ConfirmFirmwareUpdate => {
            let Some(PendingConfirm::Firmware { .. }) = state.confirm.take() else {
                return None;
            };
            let has_pending = state
                .snapshot
                .as_ref()
                .is_some_and(|s| s.layers.firmware.pending_count > 0);
            if !has_pending {
                return None;
            }
            state.firmware_updating = true;
            state.notice = None;
            Some(UpdatesCommand::UpdateFirmware)
        }
        UpdatesEvent::FirmwareUpdated(result) => {
            state.firmware_updating = false;
            match result {
                Ok(message) => {
                    if let Some(snapshot) = &mut state.snapshot {
                        snapshot.layers.firmware = FirmwareSummary {
                            pending_count: 0,
                            status: message,
                            device: None,
                        };
                    }
                    state.notice = None;
                }
                Err(reason) => {
                    state.notice = Some(format!("Firmware update did not finish: {reason}"));
                }
            }
            None
        }
    }
}

// ---- view projection ----

/// Top hero card on the System Updates page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeroCard {
    /// True when the card wears the 2px Strop copper top accent rule (`.alder-card.accent-top`).
    pub accent_top: bool,
    /// Visual tone for the leading status icon when not showing the Alder brand mark.
    pub tone: Tone,
    /// Whether to display the Alder brand mark tile instead of a status glyph.
    pub brand_mark: bool,
    /// Leading glyph when `brand_mark` is false.
    pub icon: IconName,
    /// Headline (e.g. `"Alder 26.12.1 is ready"`).
    pub title: Text,
    /// Explanatory copy.
    pub detail: Text,
    /// Optional quiet note beside or beneath the CTA (e.g. `"Applies on next restart"`).
    pub note: Option<Text>,
    /// Optional primary action button (e.g. `"Restart now"`).
    pub primary_action: Option<Action>,
    /// Optional secondary action button (e.g. `"Cancel"` when a rollback is waiting).
    pub secondary_action: Option<Action>,
}

/// One row in "What's new".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HighlightRow {
    /// Leading symbolic icon.
    pub icon: IconName,
    /// Feature title.
    pub title: Text,
    /// One-line description.
    pub detail: Text,
    /// Monospace tag pill.
    pub tag: Text,
}

/// Trailing indicator or action on a `bootc A/B` deployment row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeploymentBadge {
    /// Copper accent status pill (`Next`).
    Next(Text),
    /// Green ok status pill (`Running`).
    Running(Text),
    /// Action button to request a rollback confirmation (`Roll back…`).
    Rollback(Action),
    /// Quiet status when no action applies.
    Quiet(Text),
}

/// One row in "Versions on this computer" (`bootc A/B`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeploymentRow {
    /// Monospace version string (e.g. `"26.12.1"`).
    pub version: Text,
    /// Whether the version/title is muted (previous fallback row).
    pub muted: bool,
    /// Status summary line.
    pub title: Text,
    /// Monospace digest and signature/base metadata.
    pub meta: Text,
    /// Trailing pill or rollback button.
    pub badge: DeploymentBadge,
}

/// Trailing content of a background layer row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayerRowEnd {
    /// Quiet text status (no spam, no button).
    Quiet(Text),
    /// Explicit user-triggered action button (firmware only).
    Action(Action),
}

/// One quiet summary row for a background layer (Flatpak, VS Code, Firmware).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerRow {
    /// Leading symbolic icon.
    pub icon: IconName,
    /// Layer name.
    pub title: Text,
    /// Policy / explanation line.
    pub detail: Text,
    /// Quiet status or explicit firmware action.
    pub end: LayerRowEnd,
}

/// Complete view model for Settings → System Updates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Updates {
    /// Header metadata (e.g. `"Last checked today at 07:02"`).
    pub last_checked: Option<Text>,
    /// Whether a check is currently in flight.
    pub checking: bool,
    /// Top hero card.
    pub hero: HeroCard,
    /// Heading for release highlights (e.g. `"What's new in 26.12.1"`).
    pub highlights_heading: Option<Text>,
    /// Release highlight rows.
    pub highlights: Vec<HighlightRow>,
    /// `bootc` A/B deployment rows.
    pub deployments: Vec<DeploymentRow>,
    /// Plain row shown under "Versions on this computer" when no deployments could be read.
    pub deployments_empty_note: Option<Text>,
    /// User preferences.
    pub preferences: Preferences,
    /// Quiet background layer summaries (Flatpak, VS Code, Firmware).
    pub layers: Vec<LayerRow>,
    /// Optional transient error or status notice.
    pub notice: Option<Text>,
    /// Active confirmation dialog, if any.
    pub confirm: Option<Confirm>,
}

fn confirm_view(pending: &PendingConfirm) -> Result<Confirm, ViewError> {
    match pending {
        PendingConfirm::Rollback {
            running_version,
            target_version,
            target_digest,
        } => Confirm::new(
            Text::new(format!(
                "Roll back from Alder {running_version} to Alder {target_version}?"
            )),
            Text::new(format!(
                "This computer will start Alder {target_version} ({target_digest}) instead of \
                 Alder {running_version} on your next restart. The system and /etc will be \
                 undone. Your home folder, apps, and groves will not be undone."
            )),
            Action::new(
                ActionId::new("confirm-rollback")?,
                Text::new("Roll back"),
                Label::new(format!(
                    "Confirm roll back from Alder {running_version} to Alder {target_version}"
                ))?,
            )
            .with_emphasis(Emphasis::Danger),
            Action::new(
                ActionId::new("cancel")?,
                Text::new("Cancel"),
                Label::new("Cancel rollback")?,
            ),
        ),
        PendingConfirm::Firmware { summary } => Confirm::new(
            Text::new("Update device firmware?"),
            Text::new(format!(
                "Install {summary}. Make sure this computer is connected to AC power and do not \
                 power it off while firmware is being written. Firmware updates are never \
                 installed automatically."
            )),
            Action::new(
                ActionId::new("confirm-firmware")?,
                Text::new("Update firmware"),
                Label::new("Confirm firmware update")?,
            )
            .with_emphasis(Emphasis::Primary),
            Action::new(
                ActionId::new("cancel")?,
                Text::new("Cancel"),
                Label::new("Cancel firmware update")?,
            ),
        ),
    }
}

/// Projects [`UpdatesState`] into the view model rendered by `alder-settings`.
pub(crate) fn view(state: &UpdatesState) -> Result<Updates, ViewError> {
    let default_snapshot = UpdatesSnapshot {
        status: StatusKind::Checking,
        last_checked: None,
        deployments: Vec::new(),
        layers: LayerStatus::default(),
    };
    let snapshot = state.snapshot.as_ref().unwrap_or(&default_snapshot);

    let (hero, highlights_heading, highlights) = if state.checking
        && !matches!(snapshot.status, StatusKind::Staged { .. })
    {
        (
            HeroCard {
                accent_top: false,
                tone: Tone::Neutral,
                brand_mark: false,
                icon: IconName::new("refresh-cw")?,
                title: Text::new("Checking for updates\u{2026}"),
                detail: Text::new(
                    "Checking the update registry, bootc deployments, and background layers.",
                ),
                note: None,
                primary_action: None,
                secondary_action: None,
            },
            None,
            Vec::new(),
        )
    } else {
        match &snapshot.status {
            StatusKind::Staged {
                version,
                detail,
                highlights,
                ..
            } => {
                let mut rows = Vec::with_capacity(highlights.len());
                for item in highlights {
                    let icon = IconName::new(&item.icon).or_else(|_| IconName::new("layers"))?;
                    rows.push(HighlightRow {
                        icon,
                        title: Text::new(item.title.as_str()),
                        detail: Text::new(item.detail.as_str()),
                        tag: Text::new(item.tag.as_str()),
                    });
                }
                let heading = (!rows.is_empty())
                    .then(|| Text::new(format!("What\u{2019}s new in {version}")));
                let action = Action::new(
                    ActionId::new("restart-now")?,
                    Text::new("Restart now"),
                    Label::new(format!("Restart now to apply Alder {version}"))?,
                )
                .with_emphasis(Emphasis::Primary);
                (
                    HeroCard {
                        accent_top: true,
                        tone: Tone::Accent,
                        brand_mark: true,
                        icon: IconName::new("refresh-cw")?,
                        title: Text::new(format!("Alder {version} is ready")),
                        detail: Text::new(detail.as_str()),
                        note: Some(Text::new("Applies on next restart")),
                        primary_action: Some(action),
                        secondary_action: None,
                    },
                    heading,
                    rows,
                )
            }
            StatusKind::RollbackQueued { version, .. } => {
                let restart = Action::new(
                    ActionId::new("restart-now")?,
                    Text::new("Restart now"),
                    Label::new(format!("Restart now to roll back to Alder {version}"))?,
                )
                .with_emphasis(Emphasis::Primary);
                let cancel = Action::new(
                    ActionId::new("cancel-rollback")?,
                    Text::new("Cancel"),
                    Label::new("Cancel waiting rollback")?,
                );
                (
                    HeroCard {
                        accent_top: true,
                        tone: Tone::Accent,
                        brand_mark: true,
                        icon: IconName::new("rotate-ccw")?,
                        title: Text::new(format!("Rollback to Alder {version} is waiting")),
                        detail: Text::new(format!(
                            "The system and /etc will return to Alder {version} on your next \
                             restart. Your home folder, apps, and groves will not be undone."
                        )),
                        note: Some(Text::new("Waiting for restart")),
                        primary_action: Some(restart),
                        secondary_action: Some(cancel),
                    },
                    None,
                    Vec::new(),
                )
            }
            StatusKind::UpToDate { version, detail } => (
                HeroCard {
                    accent_top: false,
                    tone: Tone::Ok,
                    brand_mark: false,
                    icon: IconName::new("circle-check")?,
                    title: Text::new(format!("Alder {version} is up to date")),
                    detail: Text::new(detail.as_str()),
                    note: None,
                    primary_action: None,
                    secondary_action: None,
                },
                None,
                Vec::new(),
            ),
            StatusKind::Checking => (
                HeroCard {
                    accent_top: false,
                    tone: Tone::Neutral,
                    brand_mark: false,
                    icon: IconName::new("refresh-cw")?,
                    title: Text::new("Checking for updates\u{2026}"),
                    detail: Text::new(
                        "Checking the update service, system deployments, and background layers.",
                    ),
                    note: None,
                    primary_action: None,
                    secondary_action: None,
                },
                None,
                Vec::new(),
            ),
            StatusKind::Error { message } => {
                let retry = Action::new(
                    ActionId::new("check-now")?,
                    Text::new("Try again"),
                    Label::new("Try checking for updates again")?,
                );
                (
                    HeroCard {
                        accent_top: false,
                        tone: Tone::Danger,
                        brand_mark: false,
                        icon: IconName::new("circle-alert")?,
                        title: Text::new("Could not check for updates"),
                        detail: Text::new(message.as_str()),
                        note: None,
                        primary_action: Some(retry),
                        secondary_action: None,
                    },
                    None,
                    Vec::new(),
                )
            }
        }
    };

    let mut deployments = Vec::with_capacity(snapshot.deployments.len());
    for entry in &snapshot.deployments {
        let meta = if entry.meta.is_empty() {
            entry.digest.clone()
        } else {
            format!("{} · {}", entry.digest, entry.meta)
        };
        let badge = match entry.role {
            DeploymentRole::Next => DeploymentBadge::Next(Text::new("Next")),
            DeploymentRole::Running => DeploymentBadge::Running(Text::new("Running")),
            DeploymentRole::Previous if entry.can_rollback => {
                DeploymentBadge::Rollback(Action::new(
                    ActionId::new("request-rollback")?,
                    Text::new("Roll back\u{2026}"),
                    Label::new(format!("Roll back to Alder {}", entry.version))?,
                ))
            }
            DeploymentRole::Previous => DeploymentBadge::Next(Text::new("Waiting")),
        };
        deployments.push(DeploymentRow {
            version: Text::new(entry.version.as_str()),
            muted: entry.role == DeploymentRole::Previous && entry.can_rollback,
            title: Text::new(entry.summary.as_str()),
            meta: Text::new(meta),
            badge,
        });
    }

    let deployments_empty_note = if deployments.is_empty() {
        Some(Text::new(match &snapshot.status {
            StatusKind::Error { .. } => "Could not read the versions on this computer.",
            StatusKind::Checking => "Reading the versions on this computer\u{2026}",
            _ => "No versions reported by the update service.",
        }))
    } else {
        None
    };

    let fw = &snapshot.layers.firmware;
    let firmware_end = if state.firmware_updating {
        LayerRowEnd::Quiet(Text::new("Updating firmware\u{2026}"))
    } else if fw.pending_count > 0 {
        LayerRowEnd::Action(Action::new(
            ActionId::new("request-firmware")?,
            Text::new("Update firmware\u{2026}"),
            Label::new("Update device firmware")?,
        ))
    } else {
        LayerRowEnd::Quiet(Text::new(fw.status.as_str()))
    };
    let firmware_detail = if fw.pending_count > 0 && !fw.status.is_empty() {
        fw.status.as_str()
    } else {
        "Metadata checked quietly; never flashed without your confirmation."
    };

    let layers = vec![
        LayerRow {
            icon: IconName::new("package")?,
            title: Text::new("Apps"),
            detail: Text::new(
                "App updates live in Bazaar and update automatically in the background.",
            ),
            end: LayerRowEnd::Quiet(Text::new(snapshot.layers.flatpak.status.as_str())),
        },
        LayerRow {
            icon: IconName::new("code")?,
            title: Text::new("Native VS Code"),
            detail: Text::new("Updated silently in the background when not running."),
            end: LayerRowEnd::Quiet(Text::new(snapshot.layers.vscode.status.as_str())),
        },
        LayerRow {
            icon: IconName::new("cpu")?,
            title: Text::new("Firmware (fwupd)"),
            detail: Text::new(firmware_detail),
            end: firmware_end,
        },
    ];

    let confirm = state.confirm.as_ref().map(confirm_view).transpose()?;

    Ok(Updates {
        last_checked: snapshot.last_checked.as_deref().map(Text::new),
        checking: state.checking,
        hero,
        highlights_heading,
        highlights,
        deployments,
        deployments_empty_note,
        preferences: state.preferences,
        layers,
        notice: state.notice.as_deref().map(Text::new),
        confirm,
    })
}

// ---- pure bootc status --format=json parser ----

/// One deployment parsed from `bootc status --format=json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BootcDeployment {
    /// Full or short digest (`sha256:...`).
    pub digest: String,
    /// Optional image version (e.g. `"26.12.1"`).
    pub version: Option<String>,
    /// Optional ISO-8601 timestamp string from bootc.
    pub timestamp: Option<String>,
    /// Whether this deployment is pinned.
    pub pinned: bool,
}

/// Parsed fields from `bootc status --format=json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BootcInfo {
    /// Currently running image.
    pub booted: BootcDeployment,
    /// Staged next image (excluding `downloadOnly: true` deployments).
    pub staged: Option<BootcDeployment>,
    /// Previous fallback image.
    pub rollback: Option<BootcDeployment>,
    /// Whether a rollback is already queued for next restart.
    pub rollback_queued: bool,
    /// Whether `spec.image.signature` is `containerPolicy`.
    pub signature_verified: bool,
    /// Tracked image reference if reported in `spec.image.image`.
    pub origin_image: Option<String>,
    /// Update daemon phase reported by `dev.alderlinux.Update1` (`"idle"`, `"ready"`, `"failed"`, …).
    pub daemon_state: Option<String>,
    /// Human-readable skip/refusal/error detail reported by `dev.alderlinux.Update1`.
    pub last_detail: Option<String>,
}

/// Why `bootc status --format=json` text could not be parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootcParseError {
    /// Input is not valid JSON.
    NotJson,
    /// JSON is not an `org.containers.bootc/v1` `BootcHost` document.
    NotBootcHost,
    /// No booted container image was present.
    NotBooted,
}

/// Shortens a full `sha256:<64 hex>` digest to `sha256:<7 hex>` for calm display.
pub fn short_digest(digest: &str) -> String {
    if let Some(hex) = digest.strip_prefix("sha256:") {
        let short: String = hex.chars().take(7).collect();
        return format!("sha256:{short}");
    }
    digest.chars().take(16).collect()
}

/// Converts a parsed [`BootcInfo`] into an [`UpdatesSnapshot`].
pub fn snapshot_from_bootc(
    info: &BootcInfo,
    last_checked: Option<String>,
    layers: LayerStatus,
) -> UpdatesSnapshot {
    let label_for = |d: &BootcDeployment| {
        d.version
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| short_digest(&d.digest))
    };
    let sig_meta = if info.signature_verified {
        "verified signature"
    } else {
        "unverified signature"
    };

    let mut deployments = Vec::new();
    if let Some(staged) = &info.staged {
        deployments.push(DeploymentEntry {
            role: DeploymentRole::Next,
            version: label_for(staged),
            digest: short_digest(&staged.digest),
            summary: "Ready · applies on next restart".to_owned(),
            meta: sig_meta.to_owned(),
            can_rollback: false,
        });
    }
    let booted_version = label_for(&info.booted);
    let booted_summary = match &info.booted.timestamp {
        Some(ts) if ts.len() >= 10 => format!("Running now · {}", &ts[..10]),
        _ => "Running now".to_owned(),
    };
    deployments.push(DeploymentEntry {
        role: DeploymentRole::Running,
        version: booted_version.clone(),
        digest: short_digest(&info.booted.digest),
        summary: booted_summary,
        meta: info
            .origin_image
            .as_deref()
            .and_then(|img| img.rsplit('/').next())
            .unwrap_or("bootc image")
            .to_owned(),
        can_rollback: false,
    });
    if let Some(rollback) = &info.rollback {
        let meta = if rollback.pinned {
            "pinned".to_owned()
        } else {
            "previous deployment".to_owned()
        };
        deployments.push(DeploymentEntry {
            role: DeploymentRole::Previous,
            version: label_for(rollback),
            digest: short_digest(&rollback.digest),
            summary: if info.rollback_queued {
                "Waiting · applies on next restart".to_owned()
            } else {
                "Kept fallback so you can return if needed".to_owned()
            },
            meta,
            can_rollback: !info.rollback_queued,
        });
    }

    let status = if info.rollback_queued {
        let target = info.rollback.as_ref().unwrap_or(&info.booted);
        StatusKind::RollbackQueued {
            version: label_for(target),
            digest: short_digest(&target.digest),
        }
    } else if let Some(staged) = &info.staged {
        StatusKind::Staged {
            version: label_for(staged),
            digest: short_digest(&staged.digest),
            detail:
                "Verified image staged in the background. Applies cleanly on your next restart."
                    .to_owned(),
            highlights: Vec::new(),
        }
    } else if info.daemon_state.as_deref() == Some("failed") {
        let message = info
            .last_detail
            .clone()
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| "Could not complete the last system update check.".to_owned());
        StatusKind::Error { message }
    } else {
        let detail = match info.last_detail.as_deref().map(str::trim) {
            Some(why) if !why.is_empty() => format!(
                "Paused ({why}). Alder will check again automatically once conditions allow."
            ),
            _ => "No update is staged. Checked automatically in the background.".to_owned(),
        };
        StatusKind::UpToDate {
            version: booted_version,
            detail,
        }
    };

    UpdatesSnapshot {
        status,
        last_checked,
        deployments,
        layers,
    }
}

/// Port to the system update daemon (`dev.alderlinux.Update1` / `alder-updated` `Deployments`
/// adapter). Implemented by the D-Bus edge adapter in `alder-settings` and by [`FakeUpdatesPort`]
/// in pure tests.
pub trait UpdatesPort {
    /// Reads current deployments (`Status()`).
    fn status(&mut self) -> Result<BootcInfo, String>;

    /// Triggers an update check (`CheckNow()`).
    fn check_now(&mut self) -> Result<BootcInfo, String>;

    /// Requests a rollback to the previous deployment (`Rollback()`, Polkit-gated).
    fn rollback(&mut self) -> Result<BootcInfo, String>;

    /// Cancels a waiting rollback (`CancelRollback()`, Polkit-gated).
    fn cancel_rollback(&mut self) -> Result<BootcInfo, String>;
}

/// Deterministic in-memory fake for [`UpdatesPort`], matching `alder-update-core`'s `FakeSystem`
/// deployment semantics across rollback, cancel, and reboot.
#[derive(Clone, Debug)]
pub struct FakeUpdatesPort {
    /// Current deployments state.
    pub info: BootcInfo,
    /// Optional error to return on the next call.
    pub fail_next: Option<String>,
    /// Recorded calls, in order.
    pub calls: Vec<&'static str>,
}

impl FakeUpdatesPort {
    /// Creates a fake with the given deployments state.
    pub fn new(info: BootcInfo) -> Self {
        Self {
            info,
            fail_next: None,
            calls: Vec::new(),
        }
    }

    /// Simulates a system restart: a waiting rollback switches booted and previous; otherwise a
    /// staged deployment becomes booted and the previous booted image becomes rollback.
    pub fn reboot(&mut self) {
        if self.info.rollback_queued {
            if let Some(prev) = self.info.rollback.take() {
                let old_booted = std::mem::replace(&mut self.info.booted, prev);
                self.info.rollback = Some(old_booted);
            }
            self.info.staged = None;
            self.info.rollback_queued = false;
        } else if let Some(next) = self.info.staged.take() {
            let old_booted = std::mem::replace(&mut self.info.booted, next);
            self.info.rollback = Some(old_booted);
        }
    }
}

impl UpdatesPort for FakeUpdatesPort {
    fn status(&mut self) -> Result<BootcInfo, String> {
        self.calls.push("status");
        if let Some(err) = self.fail_next.take() {
            return Err(err);
        }
        Ok(self.info.clone())
    }

    fn check_now(&mut self) -> Result<BootcInfo, String> {
        self.calls.push("check_now");
        if let Some(err) = self.fail_next.take() {
            return Err(err);
        }
        Ok(self.info.clone())
    }

    fn rollback(&mut self) -> Result<BootcInfo, String> {
        self.calls.push("rollback");
        if let Some(err) = self.fail_next.take() {
            return Err(err);
        }
        if self.info.rollback.is_none() {
            return Err("no previous deployment is available for rollback".to_owned());
        }
        self.info.rollback_queued = true;
        self.info.staged = None;
        Ok(self.info.clone())
    }

    fn cancel_rollback(&mut self) -> Result<BootcInfo, String> {
        self.calls.push("cancel_rollback");
        if let Some(err) = self.fail_next.take() {
            return Err(err);
        }
        if !self.info.rollback_queued {
            return Err("no rollback is currently waiting".to_owned());
        }
        self.info.rollback_queued = false;
        Ok(self.info.clone())
    }
}

/// Parses `dev.alderlinux.Update1` `StatusSummary` JSON (returned by `alder-updated` over D-Bus)
/// into [`BootcInfo`]. Total over arbitrary strings.
pub fn parse_updated_status(input: &str) -> Result<BootcInfo, BootcParseError> {
    let root = JsonValue::parse(input).ok_or(BootcParseError::NotJson)?;
    let parse_dep = |entry: Option<&JsonValue>| -> Option<BootcDeployment> {
        let obj = entry?;
        let digest = obj.field_str("digest")?.to_owned();
        if digest.is_empty() {
            return None;
        }
        let version = obj
            .field_str("version")
            .filter(|v| !v.is_empty())
            .map(str::to_owned);
        Some(BootcDeployment {
            digest,
            version,
            timestamp: None,
            pinned: false,
        })
    };
    let booted = parse_dep(root.field("booted")).ok_or(BootcParseError::NotBooted)?;
    let rollback_queued = root.field_bool("rollback_queued").unwrap_or(false);
    let staged = if rollback_queued {
        None
    } else {
        parse_dep(root.field("staged")).filter(|s| s.digest != booted.digest)
    };
    let rollback = parse_dep(root.field("rollback"));
    let signature_verified = root.field_bool("policy_enforced").unwrap_or(false);
    let origin_image = root
        .field("origin")
        .and_then(|o| o.field_str("image"))
        .map(str::to_owned);
    let daemon_state = root
        .field_str("state")
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let last_detail = root
        .field_str("detail")
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    Ok(BootcInfo {
        booted,
        staged,
        rollback,
        rollback_queued,
        signature_verified,
        origin_image,
        daemon_state,
        last_detail,
    })
}

/// Parses `bootc status --format=json` into [`BootcInfo`]. Total over arbitrary strings.
pub fn parse_bootc_status(input: &str) -> Result<BootcInfo, BootcParseError> {
    let root = JsonValue::parse(input).ok_or(BootcParseError::NotJson)?;
    if root.field_str("apiVersion") != Some("org.containers.bootc/v1")
        || root.field_str("kind") != Some("BootcHost")
    {
        return Err(BootcParseError::NotBootcHost);
    }
    let status = root.field("status").ok_or(BootcParseError::NotBooted)?;
    let booted = parse_deployment(status.field("booted")).ok_or(BootcParseError::NotBooted)?;
    let staged_entry = status.field("staged");
    let download_only = staged_entry
        .and_then(|s| s.field_bool("downloadOnly"))
        .unwrap_or(false);
    let staged = if download_only {
        None
    } else {
        parse_deployment(staged_entry)
    };
    let rollback = parse_deployment(status.field("rollback"));
    let rollback_queued = status.field_bool("rollbackQueued").unwrap_or(false);

    let spec_image = root.field("spec").and_then(|s| s.field("image"));
    let origin_image = spec_image
        .and_then(|img| img.field_str("image"))
        .map(str::to_owned);
    let signature_verified =
        spec_image.and_then(|img| img.field_str("signature")) == Some("containerPolicy");

    Ok(BootcInfo {
        booted,
        staged,
        rollback,
        rollback_queued,
        signature_verified,
        origin_image,
        daemon_state: None,
        last_detail: None,
    })
}

fn parse_deployment(entry: Option<&JsonValue>) -> Option<BootcDeployment> {
    let entry = entry?;
    let image = entry.field("image")?;
    let digest = image.field_str("imageDigest")?.to_owned();
    if digest.is_empty() {
        return None;
    }
    let version = image
        .field_str("version")
        .filter(|v| !v.is_empty())
        .map(str::to_owned);
    let timestamp = image
        .field_str("timestamp")
        .filter(|v| !v.is_empty())
        .map(str::to_owned);
    let pinned = entry.field_bool("pinned").unwrap_or(false);
    Some(BootcDeployment {
        digest,
        version,
        timestamp,
        pinned,
    })
}

/// Parses `fwupdmgr get-updates --json` output into a [`FirmwareSummary`].
/// Pure and total over arbitrary text; never triggers installs.
pub fn parse_fwupd_updates(json: &str) -> Option<FirmwareSummary> {
    let root = JsonValue::parse(json)?;
    let devices = root.field("Devices").and_then(JsonValue::as_array)?;
    let mut pending_count: u32 = 0;
    let mut first_device: Option<String> = None;
    for device in devices {
        let Some(releases) = device.field("Releases").and_then(JsonValue::as_array) else {
            continue;
        };
        if releases.is_empty() {
            continue;
        }
        pending_count = pending_count.saturating_add(1);
        if first_device.is_none() {
            let name = device.field_str("Name").unwrap_or("Device firmware");
            let ver = releases
                .first()
                .and_then(|r| r.field_str("Version"))
                .unwrap_or("");
            first_device = Some(if ver.is_empty() {
                name.to_owned()
            } else {
                format!("{name} {ver}")
            });
        }
    }
    if pending_count == 0 {
        return Some(FirmwareSummary {
            pending_count: 0,
            status: "All device firmware is up to date".to_owned(),
            device: None,
        });
    }
    let status = match &first_device {
        Some(label) if pending_count == 1 => format!("{label} waiting · requires AC power"),
        _ => format!("{pending_count} firmware updates waiting · requires AC power"),
    };
    Some(FirmwareSummary {
        pending_count,
        status,
        device: first_device,
    })
}

// ---- minimal, total, zero-dependency JSON parser ----

#[derive(Clone, Debug, PartialEq)]
enum JsonValue {
    Null,
    Bool(bool),
    Number,
    Str(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    fn parse(input: &str) -> Option<Self> {
        let mut p = JsonParser {
            bytes: input.as_bytes(),
            pos: 0,
            depth: 0,
        };
        let value = p.value()?;
        p.ws();
        (p.pos == p.bytes.len()).then_some(value)
    }

    fn field(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Object(map) => map.get(name).filter(|v| !matches!(v, Self::Null)),
            _ => None,
        }
    }

    fn field_str(&self, name: &str) -> Option<&str> {
        match self.field(name)? {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn field_bool(&self, name: &str) -> Option<bool> {
        match self.field(name)? {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[Self]> {
        match self {
            Self::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }
}

const MAX_JSON_DEPTH: usize = 64;

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl JsonParser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.pos = self.pos.saturating_add(1);
        }
    }

    fn eat(&mut self, expected: &[u8]) -> bool {
        let end = self.pos.saturating_add(expected.len());
        if self.bytes.get(self.pos..end) == Some(expected) {
            self.pos = end;
            true
        } else {
            false
        }
    }

    fn value(&mut self) -> Option<JsonValue> {
        self.ws();
        if self.depth >= MAX_JSON_DEPTH {
            return None;
        }
        match self.peek()? {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => self.string().map(JsonValue::Str),
            b't' => self.eat(b"true").then_some(JsonValue::Bool(true)),
            b'f' => self.eat(b"false").then_some(JsonValue::Bool(false)),
            b'n' => self.eat(b"null").then_some(JsonValue::Null),
            b'-' | b'0'..=b'9' => self.number().then_some(JsonValue::Number),
            _ => None,
        }
    }

    fn object(&mut self) -> Option<JsonValue> {
        if !self.eat(b"{") {
            return None;
        }
        self.depth = self.depth.saturating_add(1);
        let mut map = BTreeMap::new();
        self.ws();
        if self.eat(b"}") {
            self.depth = self.depth.saturating_sub(1);
            return Some(JsonValue::Object(map));
        }
        loop {
            self.ws();
            let key = self.string()?;
            self.ws();
            if !self.eat(b":") {
                return None;
            }
            let val = self.value()?;
            map.insert(key, val);
            self.ws();
            if self.eat(b",") {
                continue;
            }
            if self.eat(b"}") {
                self.depth = self.depth.saturating_sub(1);
                return Some(JsonValue::Object(map));
            }
            return None;
        }
    }

    fn array(&mut self) -> Option<JsonValue> {
        if !self.eat(b"[") {
            return None;
        }
        self.depth = self.depth.saturating_add(1);
        let mut items = Vec::new();
        self.ws();
        if self.eat(b"]") {
            self.depth = self.depth.saturating_sub(1);
            return Some(JsonValue::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.ws();
            if self.eat(b",") {
                continue;
            }
            if self.eat(b"]") {
                self.depth = self.depth.saturating_sub(1);
                return Some(JsonValue::Array(items));
            }
            return None;
        }
    }

    fn string(&mut self) -> Option<String> {
        if !self.eat(b"\"") {
            return None;
        }
        let mut out = String::new();
        while let Some(b) = self.peek() {
            if b == b'"' {
                self.pos = self.pos.saturating_add(1);
                return Some(out);
            }
            if b == b'\\' {
                self.pos = self.pos.saturating_add(1);
                let esc = self.peek()?;
                self.pos = self.pos.saturating_add(1);
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let end = self.pos.saturating_add(4);
                        let hex = std::str::from_utf8(self.bytes.get(self.pos..end)?).ok()?;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        self.pos = end;
                        out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                    }
                    _ => return None,
                }
            } else if b < 0x20 {
                return None;
            } else {
                let tail = std::str::from_utf8(self.bytes.get(self.pos..)?).ok()?;
                let ch = tail.chars().next()?;
                out.push(ch);
                self.pos = self.pos.saturating_add(ch.len_utf8());
            }
        }
        None
    }

    fn number(&mut self) -> bool {
        let _ = self.eat(b"-");
        let start = self.pos;
        match self.peek() {
            Some(b'0') => self.pos = self.pos.saturating_add(1),
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos = self.pos.saturating_add(1);
                }
            }
            _ => return false,
        }
        if self.pos == start {
            return false;
        }
        if self.eat(b".") {
            let frac = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos = self.pos.saturating_add(1);
            }
            if self.pos == frac {
                return false;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos = self.pos.saturating_add(1);
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos = self.pos.saturating_add(1);
            }
            let exp = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos = self.pos.saturating_add(1);
            }
            if self.pos == exp {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
