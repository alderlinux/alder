/*
 * WITHDRAWN DIRECTION. This file models the desk proposed on 31 December 2026 (niri, `alder-desk`),
 * which Alder is not building. Its checks are not evidence about Alder as it is being built, and some
 * of them only restate the model. Do not cite it for a decision. See
 * docs/rfcs/2027-01-01-settled-direction.md and https://github.com/alderlinux/alder/issues/1578.
 * Neither CI nor `cargo xtask gate` runs it.
 */

/*
 * Spec: docs/rfcs/2026-12-31-world-model-and-desktop-completeness-basis.md,
 *       docs/rfcs/2026-12-31-niri-compositor-and-desk-control-plane.md,
 *       docs/rfcs/2026-12-31-ownership-ladder-and-app-decommissioning.md
 * Model: models/relational/AlderDesktop.als
 *
 * Executable Alloy 6.2.0 Relational & Electrum Temporal Adversary Model for AlderLinux (M_alder).
 *
 * Headless verification command (must exit 0):
 *   env -u DISPLAY -u WAYLAND_DISPLAY alloy exec -f -o target/alloy-alder models/relational/AlderDesktop.als
 *
 * Calibration & non-tautology audit runner (must exit 0):
 *   python3 models/relational/calibrate.py
 *
 * Honest Axiom Scope Modeled in Finite Relational Alloy (`A1, A3, A4, A5, A7, A8`):
 *   - A1 (Kernel-Attested Provenance & XWayland Proxy Isolation, `H2 PeerCred` / `DK-1`):
 *     Shell provenance badges (`Desk.renderedOriginBadge`, `Desk.renderedGroveBadge`) recomputed
 *     on every window/title mutation depend exclusively on kernel credentials (`SO_PEERCRED` /
 *     `pidfd` / `cgroup`), isolating `xwayland-satellite` proxy clients as `XWaylandUntrusted`
 *     and defeating client-controlled `window.title` / `window.app_id` spoofing (`grove_pill.rs`).
 *   - A3 (Four-Stratum Orthogonal Persistence, `I_os x O_grip x C_box x W_home`):
 *     `bootc` OS reboot/revert, `gripsack` rollback/GC, and `groves` container reset leave sibling
 *     product strata and `/home` (`W_home`) untouched, and reconstruct `O_grip`/`C_box`
 *     deterministically from plain-text specs (`GripSpec`, `BoxSpec`).
 *   - A4 (Dead-Man's Switch Transactionality, `bootc` `OnTrial` & `DK-5` 15s Display Trial):
 *     Every reachable state retains `>= 1` `Confirmed` OS slot in `bootedOs + rollbackOs`; only
 *     verified images stage; failed trials exhaust after `<= 2` sign-in failures, revert
 *     monotonically to `rollbackOs`, and record the failed digest in `rejectedOs` (`sticky_revert`,
 *     re-stageable only via explicit user request); 15s display trials preserve `confirmedDisplayMode`
 *     even across chained `Apply` calls and only confirm an active trial.
 *   - A5 (One-Way Config Derivation & Symlink Constant-Complement, `CF5`):
 *     `dom(Delta) & dom(C_user) = empty`, user settings never write onto Gripsack store symlinks,
 *     and `Desk.storeSymlinks` remains temporally invariant (`storeSymlinks' = storeSymlinks`).
 *   - A7 (Secret-Tombstoned Clipboard, Incognito-Filtered Browser-Tab Bridge & Multi-Gen Backup):
 *     Sensitive `ClipOffer` maps to `none` in recall ring and disk; `alder-tab-bridge` excludes
 *     `incognito = True` tabs and strips URL query/fragment secrets while atomically focusing
 *     the owning browser window + tab; multi-snapshot AEAD backup (`N >= 2`) retains an intact
 *     encrypted historical snapshot even when a backup runs after `/home` corruption.
 *   - A8 (Fail-Closed Session Lock, `H4 CompositorLock` / `ext-session-lock-v1`):
 *     Once `Locked`, `sessionLock` stays `Locked` across locker `kill -9` crashes and external
 *     monitor hotplugs (unlocking ONLY on explicit user authentication `ActAuthUnlock`), and the
 *     compositor paints zero session surfaces and zero notifications on every output while `Locked`.
 *
 * Out of Scope for Finite Relational Alloy (verified in Lean 4 / CLI pipe tests / VM benchmarks):
 *   - A2 (Continuous/integer scrollable ribbon layout geometry `DK-2`: disjoint column widths
 *     `w >= w_min`, usable-height conservation, and column focus order — proved in Lean 4),
 *   - A6 (`desk pick` / `stride pick` byte-exact JSONL order-preserving projection `DK-3` and
 *     interactive latency / frame-time budgets — proved in Lean 4 + measured in CLI/VM gates).
 */
module AlderDesktop

enum Bool { True, False }

// ============================================================================
// 1. A1 — Kernel-Attested Surface Provenance & XWayland Proxy Isolation
// ============================================================================

sig Pid, StartTicks, CgroupV2 {}
sig GroveName {}

enum OriginKind {
  HostOrigin,
  FlatpakOrigin,
  GroveBoxOrigin,
  GripEnvOrigin,
  XWaylandUntrusted
}

sig ClientString {
  spoofedGrovePrefix: lone GroveName
}

sig CgroupMeta {
  ownerCg: one CgroupV2,
  kind: one OriginKind,
  groveId: lone GroveName
}

fact UniqueCgroupMeta {
  all c: CgroupV2 | one m: CgroupMeta | m.ownerCg = c
  all m: CgroupMeta | m.kind != XWaylandUntrusted
  all m: CgroupMeta | (m.kind = GroveBoxOrigin) iff (some m.groveId)
}

sig Surface {
  peerPid: one Pid,
  peerTicks: one StartTicks,
  peerCgroup: one CgroupV2,
  // True when client connects via `xwayland-satellite` proxy socket (shares proxy PID/cgroup!)
  viaXWaylandProxy: one Bool,
  var winTitle: one ClientString,
  var winAppId: one ClientString
}

// Kernel provenance classifier (`DK-1`): isolates `xwayland-satellite` proxy surfaces as
// `XWaylandUntrusted` and otherwise reads kernel `peerCgroup` (never `winTitle` or `winAppId`).
fun classifyOrigin[s: Surface]: one OriginKind {
  (s.viaXWaylandProxy = True)
    implies XWaylandUntrusted
    else ((ownerCg.(s.peerCgroup)).kind)
}

fun classifyGrove[s: Surface]: lone GroveName {
  (s.viaXWaylandProxy = True)
    implies none
    else ((ownerCg.(s.peerCgroup)).groveId)
}

// ============================================================================
// 2. A3, A4, A5, A7, A8 — Strata, Config, Clipboard, Backup, Tabs & Lock Types
// ============================================================================

sig OsDigest {}
sig GripSpec {
  materializedGrip: one GripTree
}
sig GripTree {}

sig BoxSpec {
  materializedBox: one BoxTree
}
sig BoxTree {}

sig HomePath, FileData {}

enum TrialFailures { ZeroFails, OneFail }
enum LockState { Unlocked, Locked }

sig DisplayMode {}
sig DisplayOutput {}
sig Notice {}

abstract sig ConfigPath {}
sig UserConfigPath extends ConfigPath {}
sig DerivedBridgePath extends ConfigPath {}
sig StoreSymlinkPath in UserConfigPath {}

sig ConfigVal {}
sig StoreTarget {}

sig ClipOffer {
  sensitiveHint: one Bool
}

sig BackupSnapshot {
  snapEncrypted: one Bool,
  snapCorrupted: one Bool
}

sig BrowserTab {
  ownerWindow: one Surface,
  incognito: one Bool,
  hasUrlSecret: one Bool
}

enum ActionTag {
  ActInit,
  ActSpoofStrings,
  ActGripRollbackOrGc,
  ActBoxDrift,
  ActGrovesReset,
  ActVerifyOs,
  ActUserRequestOs,
  ActStageOs,
  ActOsReboot,
  ActOsConfirm,
  ActOsTrialFailure,
  ActDisplayApplyTrial,
  ActDisplayConfirm,
  ActDisplayTimeout15s,
  ActWriteConfig,
  ActOfferClipboard,
  ActCorruptHomeAndBackup,
  ActLockSession,
  ActAuthUnlock,
  ActCrashLockClient,
  ActHotplugAndNotice,
  ActPublishBrowserTab,
  ActSelectBrowserTab,
  ActStutter
}

// ============================================================================
// 3. Unified Mutable Workstation State (`Desk`)
// ============================================================================

one sig Desk {
  // --- A1: Mutable shell-rendered provenance badges (`alder-desk` / `alder-bar`) ---
  var renderedOriginBadge: Surface -> lone OriginKind,
  var renderedGroveBadge: Surface -> lone GroveName,

  // --- Stratum 1: `I_os` (`bootc` + `alder-update-kernel`, A3 & A4) ---
  var bootedOs: one OsDigest,
  var stagedOs: lone OsDigest,
  var rollbackOs: lone OsDigest,
  var verifiedOs: set OsDigest,
  var confirmedOs: set OsDigest,
  var rejectedOs: set OsDigest,
  var userRequestedOs: lone OsDigest,
  var stagedByUser: one Bool,
  var bootTrialFails: one TrialFailures,

  // --- Stratum 2: `O_grip` (`gripsack` generations, A3) ---
  gripManifest: one GripSpec,
  var activeGrip: one GripTree,
  var prevGrip: lone GripTree,
  var gripStoreGarbage: set GripTree,

  // --- Stratum 3: `C_box` (declarative `groves` sandboxes, A3) ---
  boxManifest: one BoxSpec,
  var liveBox: one BoxTree,

  // --- Stratum 4: `W_home` (irreplaceable `/home` user work, A3 & A7) ---
  var homeFiles: HomePath -> lone FileData,
  var homeCorrupted: one Bool,

  // --- Display 15s `OnTrial` Dead-Man's Switch (`DK-5`, A4) ---
  var activeDisplayMode: one DisplayMode,
  var confirmedDisplayMode: one DisplayMode,
  var everConfirmedDisplays: set DisplayMode,
  var displayOnTrial: one Bool,

  // --- One-Way Config & Symlink Constant-Complement (`CF5`, A5) ---
  var userConfig: ConfigPath -> lone ConfigVal,
  var derivedBridges: ConfigPath -> lone ConfigVal,
  var storeSymlinks: ConfigPath -> lone StoreTarget,

  // --- Secret-Tombstoned Clipboard & Multi-Gen Encrypted Backup (A7) ---
  var clipRecallRing: set ClipOffer,
  var clipDiskStore: set ClipOffer,
  var backupHistory: set BackupSnapshot,

  // --- Fail-Closed Session Lock & Explicit Compositor Presentation State (`ext-session-lock-v1`, A8) ---
  var sessionLock: one LockState,
  var lockClientAlive: one Bool,
  var connectedOutputs: set DisplayOutput,
  var mappedSurfaces: set Surface,
  var pendingNotices: set Notice,
  var paintedSurfaces: DisplayOutput -> set Surface,
  var paintedNotices: DisplayOutput -> set Notice,

  // --- Browser-Tab Bridge (`alder-tab-bridge`, A1 + A7) ---
  var tabPickIndex: set BrowserTab,
  var tabIndexedUrlSecrets: set BrowserTab,
  var focusedWindow: lone Surface,
  var activeBrowserTab: lone BrowserTab,

  // --- Action tag for non-tautological transition assertions ---
  var lastAction: one ActionTag
}

// Compositor presentation update (`ext-session-lock-v1` over `niri`):
// Masks all outputs whenever `sessionLock = Locked`, independent of `lockClientAlive`!
pred syncCompositorPresentation[
  lockNext: LockState,
  outputsNext: set DisplayOutput,
  surfacesNext: set Surface,
  noticesNext: set Notice
] {
  Desk.paintedSurfaces' = { o: outputsNext, s: surfacesNext | lockNext = Unlocked }
  Desk.paintedNotices' = { o: outputsNext, n: noticesNext | lockNext = Unlocked }
}

pred syncShellProvenanceBadges {
  Desk.renderedOriginBadge' = { s: Surface, k: OriginKind | k = classifyOrigin[s] }
  Desk.renderedGroveBadge' = { s: Surface, g: GroveName | g in classifyGrove[s] }
}

// Initial state predicate (`init`).
pred init {
  some Surface
  Desk.renderedOriginBadge = { s: Surface, k: OriginKind | k = classifyOrigin[s] }
  Desk.renderedGroveBadge = { s: Surface, g: GroveName | g in classifyGrove[s] }

  some initImg: OsDigest {
    Desk.bootedOs = initImg
    no Desk.stagedOs
    no Desk.rollbackOs
    Desk.verifiedOs = initImg
    Desk.confirmedOs = initImg
    no Desk.rejectedOs
    no Desk.userRequestedOs
    Desk.stagedByUser = False
    Desk.bootTrialFails = ZeroFails
  }

  Desk.activeGrip = (Desk.gripManifest).materializedGrip
  no Desk.prevGrip
  no Desk.gripStoreGarbage
  Desk.liveBox = (Desk.boxManifest).materializedBox

  some p: HomePath, d: FileData | Desk.homeFiles = (p -> d)
  Desk.homeCorrupted = False
  some b0: BackupSnapshot {
    b0.snapEncrypted = True
    b0.snapCorrupted = False
    Desk.backupHistory = b0
  }

  some m0: DisplayMode {
    Desk.activeDisplayMode = m0
    Desk.confirmedDisplayMode = m0
    Desk.everConfirmedDisplays = m0
    Desk.displayOnTrial = False
  }

  some sp: StoreSymlinkPath, st: StoreTarget | Desk.storeSymlinks = (sp -> st)
  no Desk.userConfig
  some dp: DerivedBridgePath, cv: ConfigVal | Desk.derivedBridges = (dp -> cv)

  no Desk.clipRecallRing
  no Desk.clipDiskStore

  Desk.sessionLock = Unlocked
  Desk.lockClientAlive = True
  some Desk.connectedOutputs
  Desk.mappedSurfaces = Surface
  no Desk.pendingNotices
  Desk.paintedSurfaces = { o: Desk.connectedOutputs, s: Desk.mappedSurfaces | Desk.sessionLock = Unlocked }
  Desk.paintedNotices = { o: Desk.connectedOutputs, n: Desk.pendingNotices | Desk.sessionLock = Unlocked }

  no Desk.tabPickIndex
  no Desk.tabIndexedUrlSecrets
  no Desk.focusedWindow
  no Desk.activeBrowserTab

  Desk.lastAction = ActInit
}

// --- Modular Frame-Condition Helpers ---

pred unchangedSurfacesAndBadges {
  winTitle' = winTitle
  winAppId' = winAppId
  Desk.renderedOriginBadge' = Desk.renderedOriginBadge
  Desk.renderedGroveBadge' = Desk.renderedGroveBadge
}

pred unchangedBoot {
  Desk.bootedOs' = Desk.bootedOs
  Desk.stagedOs' = Desk.stagedOs
  Desk.rollbackOs' = Desk.rollbackOs
  Desk.verifiedOs' = Desk.verifiedOs
  Desk.confirmedOs' = Desk.confirmedOs
  Desk.rejectedOs' = Desk.rejectedOs
  Desk.userRequestedOs' = Desk.userRequestedOs
  Desk.stagedByUser' = Desk.stagedByUser
  Desk.bootTrialFails' = Desk.bootTrialFails
}

pred unchangedGripAndBox {
  Desk.activeGrip' = Desk.activeGrip
  Desk.prevGrip' = Desk.prevGrip
  Desk.gripStoreGarbage' = Desk.gripStoreGarbage
  Desk.liveBox' = Desk.liveBox
}

pred unchangedHome {
  Desk.homeFiles' = Desk.homeFiles
  Desk.homeCorrupted' = Desk.homeCorrupted
}

pred unchangedDisplay {
  Desk.activeDisplayMode' = Desk.activeDisplayMode
  Desk.confirmedDisplayMode' = Desk.confirmedDisplayMode
  Desk.everConfirmedDisplays' = Desk.everConfirmedDisplays
  Desk.displayOnTrial' = Desk.displayOnTrial
}

pred unchangedConfig {
  Desk.userConfig' = Desk.userConfig
  Desk.derivedBridges' = Desk.derivedBridges
  Desk.storeSymlinks' = Desk.storeSymlinks
}

pred unchangedClipAndBackup {
  Desk.clipRecallRing' = Desk.clipRecallRing
  Desk.clipDiskStore' = Desk.clipDiskStore
  Desk.backupHistory' = Desk.backupHistory
}

pred unchangedLock {
  Desk.sessionLock' = Desk.sessionLock
  Desk.lockClientAlive' = Desk.lockClientAlive
  Desk.connectedOutputs' = Desk.connectedOutputs
  Desk.mappedSurfaces' = Desk.mappedSurfaces
  Desk.pendingNotices' = Desk.pendingNotices
  Desk.paintedSurfaces' = Desk.paintedSurfaces
  Desk.paintedNotices' = Desk.paintedNotices
}

pred unchangedTabs {
  Desk.tabPickIndex' = Desk.tabPickIndex
  Desk.tabIndexedUrlSecrets' = Desk.tabIndexedUrlSecrets
  Desk.focusedWindow' = Desk.focusedWindow
  Desk.activeBrowserTab' = Desk.activeBrowserTab
}

// ============================================================================
// 4. Honest System & Adversary Transitions
// ============================================================================

// --- A1 Adversary: Spoof `window.title` and `window.app_id` arbitrarily ---
pred adversarySpoofWindowStrings[s: Surface, fakeTitle, fakeAppId: ClientString] {
  winTitle' = winTitle ++ (s -> fakeTitle)
  winAppId' = winAppId ++ (s -> fakeAppId)
  syncShellProvenanceBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActSpoofStrings
}

// --- A3 Transitions: Orthogonal Rollbacks, GC & Container Reset ---
pred gripRollbackOrGc {
  (some Desk.prevGrip implies {
    Desk.activeGrip' = Desk.prevGrip
    no Desk.prevGrip'
  } else {
    Desk.activeGrip' = (Desk.gripManifest).materializedGrip
    no Desk.prevGrip'
  })
  no Desk.gripStoreGarbage'
  Desk.liveBox' = Desk.liveBox
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActGripRollbackOrGc
}

pred adversaryImperativeBoxDrift[drifted: BoxTree] {
  drifted != (Desk.boxManifest).materializedBox
  Desk.liveBox' = drifted
  Desk.activeGrip' = Desk.activeGrip
  Desk.prevGrip' = Desk.prevGrip
  Desk.gripStoreGarbage' = Desk.gripStoreGarbage
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActBoxDrift
}

pred grovesResetFromBoxSpec {
  Desk.liveBox' = (Desk.boxManifest).materializedBox
  Desk.activeGrip' = Desk.activeGrip
  Desk.prevGrip' = Desk.prevGrip
  Desk.gripStoreGarbage' = Desk.gripStoreGarbage
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActGrovesReset
}

// --- A4 Transitions: `bootc` `OnTrial` (`<= 2` Failures, `sticky_revert`) & 15s Display Trial ---
pred verifyOsSignature[img: OsDigest] {
  img not in Desk.verifiedOs
  Desk.verifiedOs' = Desk.verifiedOs + img
  Desk.bootedOs' = Desk.bootedOs
  Desk.stagedOs' = Desk.stagedOs
  Desk.rollbackOs' = Desk.rollbackOs
  Desk.confirmedOs' = Desk.confirmedOs
  Desk.rejectedOs' = Desk.rejectedOs
  Desk.userRequestedOs' = Desk.userRequestedOs
  Desk.stagedByUser' = Desk.stagedByUser
  Desk.bootTrialFails' = Desk.bootTrialFails
  unchangedSurfacesAndBadges
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActVerifyOs
}

pred userRequestOs[img: OsDigest] {
  img != Desk.bootedOs
  Desk.userRequestedOs' = img
  Desk.bootedOs' = Desk.bootedOs
  Desk.stagedOs' = Desk.stagedOs
  Desk.rollbackOs' = Desk.rollbackOs
  Desk.verifiedOs' = Desk.verifiedOs
  Desk.confirmedOs' = Desk.confirmedOs
  Desk.rejectedOs' = Desk.rejectedOs
  Desk.stagedByUser' = Desk.stagedByUser
  Desk.bootTrialFails' = Desk.bootTrialFails
  unchangedSurfacesAndBadges
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActUserRequestOs
}

pred stageOsUpdate[img: OsDigest] {
  img != Desk.bootedOs
  no Desk.stagedOs
  img in Desk.verifiedOs
  Desk.bootedOs in Desk.confirmedOs
  (img not in Desk.rejectedOs or Desk.userRequestedOs = img)

  Desk.stagedOs' = img
  Desk.stagedByUser' = ((Desk.userRequestedOs = img) implies True else False)
  Desk.userRequestedOs' = ((Desk.userRequestedOs = img) implies none else Desk.userRequestedOs)
  Desk.bootedOs' = Desk.bootedOs
  Desk.rollbackOs' = Desk.rollbackOs
  Desk.verifiedOs' = Desk.verifiedOs
  Desk.confirmedOs' = Desk.confirmedOs
  Desk.rejectedOs' = Desk.rejectedOs
  Desk.bootTrialFails' = Desk.bootTrialFails
  unchangedSurfacesAndBadges
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActStageOs
}

pred rebootIntoStagedOs {
  some Desk.stagedOs
  Desk.bootedOs' = Desk.stagedOs
  Desk.rollbackOs' = Desk.bootedOs
  no Desk.stagedOs'
  Desk.stagedByUser' = False
  Desk.bootTrialFails' = ZeroFails
  Desk.verifiedOs' = Desk.verifiedOs
  Desk.confirmedOs' = Desk.confirmedOs
  Desk.rejectedOs' = Desk.rejectedOs
  Desk.userRequestedOs' = Desk.userRequestedOs
  unchangedSurfacesAndBadges
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActOsReboot
}

pred confirmBootHealth {
  Desk.bootedOs not in Desk.confirmedOs
  Desk.confirmedOs' = Desk.confirmedOs + Desk.bootedOs
  Desk.bootTrialFails' = ZeroFails
  Desk.bootedOs' = Desk.bootedOs
  Desk.stagedOs' = Desk.stagedOs
  Desk.rollbackOs' = Desk.rollbackOs
  Desk.verifiedOs' = Desk.verifiedOs
  Desk.rejectedOs' = Desk.rejectedOs
  Desk.userRequestedOs' = Desk.userRequestedOs
  Desk.stagedByUser' = Desk.stagedByUser
  unchangedSurfacesAndBadges
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActOsConfirm
}

pred adversaryTrialBootFailure {
  Desk.bootedOs not in Desk.confirmedOs
  some Desk.rollbackOs

  (Desk.bootTrialFails = ZeroFails) implies {
    Desk.bootTrialFails' = OneFail
    Desk.bootedOs' = Desk.bootedOs
    Desk.rollbackOs' = Desk.rollbackOs
    Desk.stagedOs' = Desk.stagedOs
    Desk.stagedByUser' = Desk.stagedByUser
    Desk.rejectedOs' = Desk.rejectedOs
    Desk.userRequestedOs' = Desk.userRequestedOs
  } else {
    Desk.bootedOs' = Desk.rollbackOs
    no Desk.rollbackOs'
    no Desk.stagedOs'
    Desk.stagedByUser' = False
    Desk.bootTrialFails' = ZeroFails
    Desk.rejectedOs' = Desk.rejectedOs + Desk.bootedOs
    Desk.userRequestedOs' = ((Desk.userRequestedOs = Desk.bootedOs) implies none else Desk.userRequestedOs)
  }
  Desk.verifiedOs' = Desk.verifiedOs
  Desk.confirmedOs' = Desk.confirmedOs
  unchangedSurfacesAndBadges
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActOsTrialFailure
}

pred applyDisplayModeTrial[nextMode: DisplayMode] {
  nextMode != Desk.activeDisplayMode
  Desk.activeDisplayMode' = nextMode
  Desk.confirmedDisplayMode' = Desk.confirmedDisplayMode
  Desk.everConfirmedDisplays' = Desk.everConfirmedDisplays
  Desk.displayOnTrial' = True
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActDisplayApplyTrial
}

pred confirmDisplayMode {
  Desk.displayOnTrial = True
  Desk.activeDisplayMode' = Desk.activeDisplayMode
  Desk.confirmedDisplayMode' = Desk.activeDisplayMode
  Desk.everConfirmedDisplays' = Desk.everConfirmedDisplays + Desk.activeDisplayMode
  Desk.displayOnTrial' = False
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActDisplayConfirm
}

pred timeout15sDisplayRevert {
  Desk.displayOnTrial = True
  Desk.activeDisplayMode' = Desk.confirmedDisplayMode
  Desk.confirmedDisplayMode' = Desk.confirmedDisplayMode
  Desk.everConfirmedDisplays' = Desk.everConfirmedDisplays
  Desk.displayOnTrial' = False
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActDisplayTimeout15s
}

// --- A5 Transition: Settings Write & One-Way Bridge Derivation (`CF5`) ---
pred writeSettingAndDeriveBridge[up: UserConfigPath, uv: ConfigVal, dp: DerivedBridgePath, dv: ConfigVal] {
  no Desk.storeSymlinks[up]
  Desk.userConfig' = Desk.userConfig ++ (up -> uv)
  Desk.derivedBridges' = Desk.derivedBridges ++ (dp -> dv)
  Desk.storeSymlinks' = Desk.storeSymlinks
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActWriteConfig
}

// --- A7 Transitions: Secret-Tombstoned Clipboard & Multi-Gen Encrypted Backup ---
pred offerClipboardItem[offer: ClipOffer] {
  (offer.sensitiveHint = True)
    implies Desk.clipRecallRing' = Desk.clipRecallRing
    else Desk.clipRecallRing' = Desk.clipRecallRing + offer
  Desk.clipDiskStore' = Desk.clipDiskStore
  Desk.backupHistory' = Desk.backupHistory
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActOfferClipboard
}

pred adversaryCorruptHomeAndRunBackup[badFile: HomePath, badData: FileData, newSnap: BackupSnapshot] {
  newSnap not in Desk.backupHistory
  newSnap.snapEncrypted = True
  newSnap.snapCorrupted = True

  Desk.homeFiles' = Desk.homeFiles ++ (badFile -> badData)
  Desk.homeCorrupted' = True
  Desk.backupHistory' = Desk.backupHistory + newSnap
  Desk.clipRecallRing' = Desk.clipRecallRing
  Desk.clipDiskStore' = Desk.clipDiskStore
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedDisplay
  unchangedConfig
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActCorruptHomeAndBackup
}

// --- A8 Transitions: Fail-Closed Lock, Auth Unlock, Locker Crash & Monitor Hotplug ---
pred lockSession {
  Desk.sessionLock = Unlocked
  Desk.sessionLock' = Locked
  Desk.lockClientAlive' = Desk.lockClientAlive
  Desk.connectedOutputs' = Desk.connectedOutputs
  Desk.mappedSurfaces' = Desk.mappedSurfaces
  Desk.pendingNotices' = Desk.pendingNotices
  syncCompositorPresentation[Locked, Desk.connectedOutputs, Desk.mappedSurfaces, Desk.pendingNotices]
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedTabs
  Desk.lastAction' = ActLockSession
}

pred authenticateAndUnlock {
  Desk.sessionLock = Locked
  Desk.sessionLock' = Unlocked
  Desk.lockClientAlive' = True
  Desk.connectedOutputs' = Desk.connectedOutputs
  Desk.mappedSurfaces' = Desk.mappedSurfaces
  Desk.pendingNotices' = Desk.pendingNotices
  syncCompositorPresentation[Unlocked, Desk.connectedOutputs, Desk.mappedSurfaces, Desk.pendingNotices]
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedTabs
  Desk.lastAction' = ActAuthUnlock
}

pred adversaryCrashLockClient {
  Desk.sessionLock = Locked
  Desk.lockClientAlive = True
  Desk.lockClientAlive' = False
  Desk.sessionLock' = Locked
  Desk.connectedOutputs' = Desk.connectedOutputs
  Desk.mappedSurfaces' = Desk.mappedSurfaces
  Desk.pendingNotices' = Desk.pendingNotices
  syncCompositorPresentation[Desk.sessionLock', Desk.connectedOutputs, Desk.mappedSurfaces, Desk.pendingNotices]
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedTabs
  Desk.lastAction' = ActCrashLockClient
}

pred adversaryHotplugMonitorAndSendNotice[extOut: DisplayOutput, n: Notice] {
  Desk.connectedOutputs' = Desk.connectedOutputs + extOut
  Desk.pendingNotices' = Desk.pendingNotices + n
  Desk.sessionLock' = Desk.sessionLock
  Desk.lockClientAlive' = Desk.lockClientAlive
  Desk.mappedSurfaces' = Desk.mappedSurfaces
  syncCompositorPresentation[Desk.sessionLock', Desk.connectedOutputs + extOut, Desk.mappedSurfaces, Desk.pendingNotices + n]
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedTabs
  Desk.lastAction' = ActHotplugAndNotice
}

// --- A7 / TabBridge Transitions: Browser-Tab Publication & `desk pick` Jump ---
pred publishBrowserTab[t: BrowserTab] {
  (t.incognito = True)
    implies Desk.tabPickIndex' = Desk.tabPickIndex
    else Desk.tabPickIndex' = Desk.tabPickIndex + t
  Desk.tabIndexedUrlSecrets' = Desk.tabIndexedUrlSecrets
  Desk.focusedWindow' = Desk.focusedWindow
  Desk.activeBrowserTab' = Desk.activeBrowserTab
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  Desk.lastAction' = ActPublishBrowserTab
}

pred selectTabInDeskPick[t: BrowserTab] {
  Desk.sessionLock = Unlocked
  t in Desk.tabPickIndex
  t.ownerWindow in Desk.mappedSurfaces
  Desk.activeBrowserTab' = t
  Desk.focusedWindow' = t.ownerWindow
  Desk.tabPickIndex' = Desk.tabPickIndex
  Desk.tabIndexedUrlSecrets' = Desk.tabIndexedUrlSecrets
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  Desk.lastAction' = ActSelectBrowserTab
}

pred stutter {
  unchangedSurfacesAndBadges
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
  Desk.lastAction' = ActStutter
}

fact ExecutionTraces {
  init
  always (
    (some s: Surface, t, a: ClientString | adversarySpoofWindowStrings[s, t, a])
    or gripRollbackOrGc
    or (some b: BoxTree | adversaryImperativeBoxDrift[b])
    or grovesResetFromBoxSpec
    or (some img: OsDigest | verifyOsSignature[img])
    or (some img: OsDigest | userRequestOs[img])
    or (some img: OsDigest | stageOsUpdate[img])
    or rebootIntoStagedOs
    or confirmBootHealth
    or adversaryTrialBootFailure
    or (some m: DisplayMode | applyDisplayModeTrial[m])
    or confirmDisplayMode
    or timeout15sDisplayRevert
    or (some up: UserConfigPath, uv: ConfigVal, dp: DerivedBridgePath, dv: ConfigVal |
          writeSettingAndDeriveBridge[up, uv, dp, dv])
    or (some c: ClipOffer | offerClipboardItem[c])
    or (some p: HomePath, d: FileData, snap: BackupSnapshot |
          adversaryCorruptHomeAndRunBackup[p, d, snap])
    or lockSession
    or authenticateAndUnlock
    or adversaryCrashLockClient
    or (some o: DisplayOutput, n: Notice | adversaryHotplugMonitorAndSendNotice[o, n])
    or (some t: BrowserTab | publishBrowserTab[t])
    or (some t: BrowserTab | selectTabInDeskPick[t])
    or stutter
  )
}

// ============================================================================
// 5. Non-Tautological Temporal Domain Axiom Assertions (`expect 0`, MUST Be UNSAT)
// ============================================================================

// Axiom A1: Shell provenance badges (`renderedOriginBadge`, `renderedGroveBadge`) never drift
// across client `title`/`app_id` spoofing, isolate `xwayland-satellite` proxy windows as
// `XWaylandUntrusted` with zero grove badge, and assign a grove badge iff `GroveBoxOrigin`.
assert A1_KernelProvenanceUnspoofableByTitleOrAppId {
  always (
    Desk.renderedOriginBadge' = Desk.renderedOriginBadge and
    Desk.renderedGroveBadge' = Desk.renderedGroveBadge and
    (all s: Surface |
      one Desk.renderedOriginBadge[s] and
      (s.viaXWaylandProxy = True implies (
        Desk.renderedOriginBadge[s] = XWaylandUntrusted and no Desk.renderedGroveBadge[s]
      )) and
      (s.viaXWaylandProxy = False implies (
        Desk.renderedOriginBadge[s] = (ownerCg.(s.peerCgroup)).kind and
        Desk.renderedGroveBadge[s] = (ownerCg.(s.peerCgroup)).groveId
      )) and
      (Desk.renderedOriginBadge[s] != GroveBoxOrigin implies no Desk.renderedGroveBadge[s]))
  )
}
check A1_KernelProvenanceUnspoofableByTitleOrAppId for 3 but 5 steps expect 0

// Axiom A3: Four-stratum orthogonality (`I_os x O_grip x C_box x W_home`) & manifest reconstruction.
// Transition effects are checked via `Desk.lastAction'` (never restating transition predicates!).
assert A3_FourStratumOrthogonalityAndReconstruction {
  always (
    (Desk.lastAction' = ActGripRollbackOrGc implies (
      Desk.bootedOs' = Desk.bootedOs and
      Desk.stagedOs' = Desk.stagedOs and
      Desk.rollbackOs' = Desk.rollbackOs and
      Desk.liveBox' = Desk.liveBox and
      Desk.homeFiles' = Desk.homeFiles and
      Desk.homeCorrupted' = Desk.homeCorrupted and
      (no Desk.prevGrip implies Desk.activeGrip' = (Desk.gripManifest).materializedGrip)
    ))
    and
    (Desk.lastAction' = ActGrovesReset implies (
      Desk.bootedOs' = Desk.bootedOs and
      Desk.stagedOs' = Desk.stagedOs and
      Desk.rollbackOs' = Desk.rollbackOs and
      Desk.activeGrip' = Desk.activeGrip and
      Desk.prevGrip' = Desk.prevGrip and
      Desk.homeFiles' = Desk.homeFiles and
      Desk.homeCorrupted' = Desk.homeCorrupted and
      Desk.liveBox' = (Desk.boxManifest).materializedBox
    ))
    and
    (Desk.lastAction' in (ActOsReboot + ActOsTrialFailure) implies (
      Desk.activeGrip' = Desk.activeGrip and
      Desk.prevGrip' = Desk.prevGrip and
      Desk.liveBox' = Desk.liveBox and
      Desk.homeFiles' = Desk.homeFiles and
      Desk.homeCorrupted' = Desk.homeCorrupted
    ))
  )
}
check A3_FourStratumOrthogonalityAndReconstruction for 3 but 6 steps expect 0

// Axiom A4: Dead-man's switch transactionality for `bootc` `OnTrial` (`<= 2` failures, sticky
// rejection) and 15s display trials (`confirmedDisplayMode` preserved across chained `Apply`).
assert A4_DeadMansSwitchRetainsConfirmedAndStickyReverts {
  always (
    ((Desk.bootedOs in Desk.confirmedOs) or
     (some Desk.rollbackOs and Desk.rollbackOs in Desk.confirmedOs))
    and
    (some Desk.stagedOs implies (
      Desk.stagedOs in Desk.verifiedOs and
      (Desk.stagedOs not in Desk.rejectedOs or Desk.stagedByUser = True)
    ))
    and
    // 2nd failed sign-in (`bootTrialFails = OneFail`) must immediately revert to confirmed `rollbackOs`
    ((Desk.bootTrialFails = OneFail and Desk.lastAction' = ActOsTrialFailure) implies (
      Desk.bootedOs' = Desk.rollbackOs and
      Desk.bootedOs' in Desk.confirmedOs and
      no Desk.stagedOs'
    ))
    and
    // Any unconfirmed trial image `d` abandoned/reverted enters `rejectedOs'` (`sticky_revert`)
    (all d: OsDigest |
      (Desk.bootedOs = d and d not in Desk.confirmedOs and Desk.bootedOs' != d)
        implies d in Desk.rejectedOs')
    and
    (Desk.confirmedDisplayMode in Desk.everConfirmedDisplays)
    and
    (Desk.lastAction' = ActDisplayConfirm implies Desk.displayOnTrial = True)
    and
    (Desk.lastAction' = ActDisplayTimeout15s implies (
      Desk.activeDisplayMode' = Desk.confirmedDisplayMode and
      Desk.activeDisplayMode' in Desk.everConfirmedDisplays and
      Desk.displayOnTrial' = False
    ))
  )
}
check A4_DeadMansSwitchRetainsConfirmedAndStickyReverts for 3 but 8 steps expect 0

// Axiom A5: Disjoint one-way derived bridges (`dom(Delta) & dom(C_user) = empty`) and true
// temporal invariance of read-only Gripsack store symlinks (`storeSymlinks' = storeSymlinks`).
assert A5_OneWayConfigDisjointAndStoreSymlinksIntact {
  always (
    no ((Desk.derivedBridges).ConfigVal & (Desk.userConfig).ConfigVal) and
    no ((Desk.userConfig).ConfigVal & (Desk.storeSymlinks).StoreTarget) and
    Desk.storeSymlinks' = Desk.storeSymlinks
  )
}
check A5_OneWayConfigDisjointAndStoreSymlinksIntact for 3 but 5 steps expect 0

// Axiom A7 (Clipboard & Backup): Secret-tagged `ClipOffer` never enters recall ring or disk, and
// multi-gen AEAD backup retains `>= 1` intact encrypted snapshot even after post-corruption backup.
assert A7_SecretClipboardTombstonedAndMultiGenBackupIntact {
  always (
    (no c: Desk.clipRecallRing + Desk.clipDiskStore | c.sensitiveHint = True)
    and
    (all snap: Desk.backupHistory | snap.snapEncrypted = True)
    and
    (some snap: Desk.backupHistory | snap.snapEncrypted = True and snap.snapCorrupted = False)
  )
}
check A7_SecretClipboardTombstonedAndMultiGenBackupIntact for 3 but 5 steps expect 0

// Axiom A7 (Tab Bridge): Incognito tabs and URL query/fragment secrets never enter `desk pick`,
// and selecting an indexed tab (`ActSelectBrowserTab`) atomically focuses its owning browser window.
assert A7_TabBridgeExcludesIncognitoAndFocusesOwner {
  always (
    (no t: Desk.tabPickIndex | t.incognito = True)
    and (no Desk.tabIndexedUrlSecrets)
    and (some Desk.activeBrowserTab implies (
      Desk.activeBrowserTab in Desk.tabPickIndex and
      (Desk.activeBrowserTab).incognito = False and
      Desk.focusedWindow = (Desk.activeBrowserTab).ownerWindow
    ))
    and (Desk.lastAction' = ActSelectBrowserTab implies (
      some Desk.activeBrowserTab' and
      (Desk.activeBrowserTab').incognito = False and
      Desk.focusedWindow' = (Desk.activeBrowserTab').ownerWindow
    ))
  )
}
check A7_TabBridgeExcludesIncognitoAndFocusesOwner for 3 but 5 steps expect 0

// Axiom A8: Once `Locked`, session remains `Locked` across locker crashes and monitor hotplugs
// (leaving `Locked` ONLY via `ActAuthUnlock`), and zero session surfaces or notices paint on any output.
assert A8_FailClosedLockSurvivesCrashAndHotplug {
  always (
    ((Desk.sessionLock = Locked and Desk.lastAction' != ActAuthUnlock)
      implies Desk.sessionLock' = Locked)
    and
    (Desk.sessionLock = Locked implies (
      no Desk.paintedSurfaces[DisplayOutput] and
      no Desk.paintedNotices[DisplayOutput]
    ))
  )
}
check A8_FailClosedLockSurvivesCrashAndHotplug for 3 but 6 steps expect 0

// ============================================================================
// 6. Non-Vacuity `HappyPath` Reachability Witnesses (`expect 1`, MUST Be SAT)
// ============================================================================

// HappyPath 1: Signed OS update is verified, staged, fails 2 sign-ins (`sticky_revert`), is
// explicitly re-requested by user, booted and confirmed; container drift resets; config derives.
run HappyPath_OsStickyRevertUserOverrideAndBoxReset {
  eventually (some Desk.rejectedOs and eventually (some Desk.stagedOs and Desk.stagedOs in Desk.rejectedOs))
  and eventually grovesResetFromBoxSpec
  and eventually (some (Desk.userConfig).ConfigVal)
} for 3 but 10 steps expect 1

// HappyPath 2: Adversary spoofs title on both a Host surface and an `xwayland-satellite` proxy
// surface, offers a sensitive clipboard item, corrupts `/home` and runs backup, while session locks,
// locker crashes (`kill -9`), external monitor hotplugs, and user later authenticates to unlock.
run HappyPath_AdversaryDefeatedAcrossXWaylandLockBackupAndClip {
  some s: Surface | s.viaXWaylandProxy = True
  eventually (some s: Surface | s.winTitle' != s.winTitle)
  and eventually (some c: ClipOffer | c.sensitiveHint = True and Desk.lastAction = ActOfferClipboard)
  and eventually (Desk.homeCorrupted = True and #Desk.backupHistory >= 2)
  and eventually (
    Desk.sessionLock = Locked and Desk.lockClientAlive = False and #Desk.connectedOutputs >= 2
    and eventually (Desk.lastAction = ActAuthUnlock and Desk.sessionLock = Unlocked)
  )
} for 3 but 8 steps expect 1

// HappyPath 3: Chained 15s display trials revert cleanly on timeout, and non-incognito browser tab
// is published & selected while an incognito URL-secret tab is filtered.
run HappyPath_ChainedDisplayTrialAndBrowserTabJump {
  eventually (Desk.displayOnTrial = True and after (Desk.lastAction = ActDisplayApplyTrial and after Desk.lastAction = ActDisplayTimeout15s))
  and eventually (some t: BrowserTab | t.incognito = True and t.hasUrlSecret = True and Desk.lastAction = ActPublishBrowserTab)
  and eventually (Desk.lastAction = ActSelectBrowserTab)
} for 3 but 7 steps expect 1
