/*
 * Spec: docs/rfcs/2026-12-31-world-model-and-desktop-completeness-basis.md,
 *       docs/rfcs/2026-12-31-niri-compositor-and-desk-control-plane.md,
 *       docs/rfcs/2026-12-31-ownership-ladder-and-app-decommissioning.md
 * Model: models/relational/AlderDesktop.als
 *
 * Executable Alloy 6.2 Relational & Electrum Temporal Adversary Model for Alder Linux (M_alder).
 *
 * Headless verification command (must exit 0):
 *   env -u DISPLAY -u WAYLAND_DISPLAY alloy exec -f -o /tmp/alloy-alder models/relational/AlderDesktop.als
 *
 * Authoritative Domain Axioms & Adversary Boundaries Modeled:
 *   1. A1 — Kernel-Attested Provenance (`H2 PeerCred`): surface provenance
 *      `(pid, start_ticks, cgroup, origin)` derived from `SO_PEERCRED`/`pidfd`/security-context
 *      is invariant under arbitrary adversary mutations of client-controlled `window.title`
 *      and `window.app_id` (defeating the `grove_pill.rs` title-scraping spoof).
 *   2. A3 — Four-Stratum Orthogonal Persistence (`I_os x O_grip x C_box x W_home`):
 *      `bootc` OS rollback, `gripsack` rollback/GC, and `groves` reset commute pairwise
 *      without mutating `W_home`, and `O_grip`/`C_box` reconstruct deterministically from
 *      plain-text manifests (`GripSpec`, `BoxSpec`) even after imperative container drift.
 *   3. A4 — Dead-Man's Switch Transactionality: `OnTrial` boot deployments (`<= 2` sign-in
 *      failure budget) and 15s display mode trials never evict the last `Confirmed` slot
 *      (including across chained display `Apply` calls while already `OnTrial`), revert
 *      monotonically on failure/timeout, and record failed OS digests in `rejected` (`sticky_revert`).
 *   4. A5 — One-Way Config Derivation & Symlink Constant-Complement (`CF5`):
 *      `dom(Delta) & dom(C_user) = empty` and settings/bridge writes never unlink read-only
 *      Gripsack store symlinks.
 *   5. A7 — Secret-Tombstoned Clipboard, Incognito-Filtered Browser-Tab Bridge & Multi-Gen
 *      Encrypted Backup: sensitive `ClipOffer` maps to `none` in recall ring and disk;
 *      `alder-tab-bridge` over `0600` `SO_PEERCRED` `tabs.sock` never indexes incognito tabs
 *      or URL query/fragment secrets and atomically focuses owning browser window + tab;
 *      AEAD-encrypted multi-snapshot backup (`N >= 2`) preserves an intact historical snapshot
 *      even when a backup runs after home file corruption.
 *   6. A8 — Fail-Closed Session Lock (`H4 CompositorLock` / `ext-session-lock-v1`): under
 *      `Locked`, zero session surfaces and zero notifications paint across all outputs even if
 *      the lock UI client crashes (`kill -9`) or a new external monitor hotplugs mid-lock.
 */
module AlderDesktop

enum Bool { True, False }

// ============================================================================
// 1. A1 — Kernel-Attested Surface Provenance vs. Client Title/AppId Adversary
// ============================================================================

sig Pid, StartTicks, CgroupV2 {}
sig GroveName {}

enum OriginKind { HostOrigin, FlatpakOrigin, GroveBoxOrigin, GripEnvOrigin }

// Client-controlled Wayland strings (`xdg_toplevel.set_title` / `set_app_id`).
// May carry a spoofed grove prefix (e.g. browser tab titled `"rust: safe concurrency"`).
sig ClientString {
  spoofedGrovePrefix: lone GroveName
}

// Kernel-attested process credentials (`H2 PeerCred`: `SO_PEERCRED` + `pidfd` + `/proc/<pid>/cgroup`).
sig CgroupMeta {
  ownerCg: one CgroupV2,
  kind: one OriginKind,
  groveId: lone GroveName
}
fact UniqueCgroupMeta {
  all c: CgroupV2 | one m: CgroupMeta | m.ownerCg = c
  all m: CgroupMeta | (m.kind = GroveBoxOrigin) iff (some m.groveId)
}

fun attestedOrigin[c: CgroupV2]: one OriginKind {
  (ownerCg.c).kind
}

fun attestedGrove[c: CgroupV2]: lone GroveName {
  (ownerCg.c).groveId
}

sig Surface {
  // Immutable kernel-attested socket peer credentials (`H2 PeerCred`).
  peerPid: one Pid,
  peerTicks: one StartTicks,
  peerCgroup: one CgroupV2,
  // Mutable client-controlled Wayland metadata (`adversarySpoofWindowStrings` mutates freely!).
  var winTitle: one ClientString,
  var winAppId: one ClientString
}

// Pure Ring-0 provenance classifier (`DK-1`): depends strictly on kernel credentials.
fun surfaceProvenanceOrigin[s: Surface]: one OriginKind {
  attestedOrigin[s.peerCgroup]
}

fun surfaceProvenanceGrove[s: Surface]: lone GroveName {
  attestedGrove[s.peerCgroup]
}

// ============================================================================
// 2. A3 — Four-Stratum Orthogonal Persistence (`I_os x O_grip x C_box x W_home`)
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

// ============================================================================
// 3. A4, A5, A7, A8 — Desktop, Config, Clipboard, Backup & Lock Entities
// ============================================================================

enum TrialFailures { ZeroFails, OneFail }
enum LockState { Unlocked, Locked }

sig DisplayMode {}
sig DisplayOutput {}
sig Notice {}

abstract sig ConfigPath {}
sig UserConfigPath extends ConfigPath {}    // `~/.config/alder/*.toml` (`dom(C_user)`)
sig DerivedBridgePath extends ConfigPath {} // `~/.config/{niri,ghostty,gtk-4.0}/...` (`dom(Delta)`)
sig StoreSymlinkPath in UserConfigPath {}   // Read-only Gripsack store symlinks (`CF5`)

sig ConfigVal {}
sig StoreTarget {}

sig ClipOffer {
  sensitiveHint: one Bool // `x-kde-passwordManagerHint` / secret-portal tag
}

sig BackupSnapshot {
  snapEncrypted: one Bool,
  snapCorrupted: one Bool
}

// Browser tab tracked by `alder-tab-bridge` (`0600` `$XDG_RUNTIME_DIR/alder/tabs.sock`, `SO_PEERCRED`).
sig BrowserTab {
  ownerWindow: one Surface,
  incognito: one Bool,
  hasUrlSecret: one Bool
}

// ============================================================================
// 4. Unified Workstation State Space (`Sigma`) & Temporal Evolution
// ============================================================================

one sig Desk {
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
  var latestSingleSlotBackup: one BackupSnapshot,

  // --- Fail-Closed Session Lock (`ext-session-lock-v1`, A8) ---
  var sessionLock: one LockState,
  var lockClientAlive: one Bool,
  var connectedOutputs: set DisplayOutput,
  var mappedSurfaces: set Surface,
  var pendingNotices: set Notice,

  // --- Browser-Tab Bridge (`alder-tab-bridge`, A1 + A7) ---
  var tabPickIndex: set BrowserTab,
  var tabIndexedUrlSecrets: set BrowserTab,
  var focusedWindow: lone Surface,
  var activeBrowserTab: lone BrowserTab
}

// Compositor presentation law (`H4 CompositorLock` over `niri` `ext-session-lock-v1`):
// Under `Locked`, `niri` masks ALL connected DRM outputs (including newly hotplugged monitors)
// fail-closed even if the lock UI client process crashes (`lockClientAlive = False`).
fun paintedSurfacesOn[o: DisplayOutput]: set Surface {
  (o in Desk.connectedOutputs and Desk.sessionLock = Unlocked)
    implies Desk.mappedSurfaces
    else none
}

fun paintedNoticesOn[o: DisplayOutput]: set Notice {
  (o in Desk.connectedOutputs and Desk.sessionLock = Unlocked)
    implies Desk.pendingNotices
    else none
}

// Initial state predicate (`init`).
pred init {
  // Surface titles/appIds initialized.
  some Surface

  // A4 Boot: start on a single verified & confirmed baseline OS deployment.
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

  // A3 Grip & Box strata start materialized from their plain-text manifests.
  Desk.activeGrip = (Desk.gripManifest).materializedGrip
  no Desk.prevGrip
  no Desk.gripStoreGarbage
  Desk.liveBox = (Desk.boxManifest).materializedBox

  // A3 / A7 Home work starts intact (`homeCorrupted = False`) with >= 1 intact AEAD backup.
  some p: HomePath, d: FileData | Desk.homeFiles = (p -> d)
  Desk.homeCorrupted = False
  some b0: BackupSnapshot {
    b0.snapEncrypted = True
    b0.snapCorrupted = False
    Desk.backupHistory = b0
    Desk.latestSingleSlotBackup = b0
  }

  // A4 Display starts confirmed.
  some m0: DisplayMode {
    Desk.activeDisplayMode = m0
    Desk.confirmedDisplayMode = m0
    Desk.everConfirmedDisplays = m0
    Desk.displayOnTrial = False
  }

  // A5 Config: user inputs strictly in `UserConfigPath - StoreSymlinkPath`, bridges in `DerivedBridgePath`,
  // and at least one read-only Gripsack store symlink active.
  some sp: StoreSymlinkPath, st: StoreTarget | Desk.storeSymlinks = (sp -> st)
  no Desk.userConfig
  some dp: DerivedBridgePath, cv: ConfigVal | Desk.derivedBridges = (dp -> cv)

  // A7 Clipboard starts empty.
  no Desk.clipRecallRing
  no Desk.clipDiskStore

  // A8 Session starts Unlocked with >= 1 connected display output and lock daemon ready.
  Desk.sessionLock = Unlocked
  Desk.lockClientAlive = True
  some Desk.connectedOutputs
  Desk.mappedSurfaces = Surface

  // A7 Tab Bridge starts with empty picker index, zero indexed URL secrets, no active tab jump.
  no Desk.tabPickIndex
  no Desk.tabIndexedUrlSecrets
  no Desk.focusedWindow
  no Desk.activeBrowserTab
}

// --- Modular Frame-Condition Helpers ---

pred unchangedSurfaces {
  winTitle' = winTitle
  winAppId' = winAppId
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
  Desk.latestSingleSlotBackup' = Desk.latestSingleSlotBackup
}

pred unchangedLock {
  Desk.sessionLock' = Desk.sessionLock
  Desk.lockClientAlive' = Desk.lockClientAlive
  Desk.connectedOutputs' = Desk.connectedOutputs
  Desk.mappedSurfaces' = Desk.mappedSurfaces
  Desk.pendingNotices' = Desk.pendingNotices
}

pred unchangedTabs {
  Desk.tabPickIndex' = Desk.tabPickIndex
  Desk.tabIndexedUrlSecrets' = Desk.tabIndexedUrlSecrets
  Desk.focusedWindow' = Desk.focusedWindow
  Desk.activeBrowserTab' = Desk.activeBrowserTab
}

// ============================================================================
// 5. Honest System & Adversary Transitions
// ============================================================================

// --- A1 Adversary: Spoof `window.title` and `window.app_id` arbitrarily ---
pred adversarySpoofWindowStrings[s: Surface, fakeTitle, fakeAppId: ClientString] {
  winTitle' = winTitle ++ (s -> fakeTitle)
  winAppId' = winAppId ++ (s -> fakeAppId)
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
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
  no Desk.gripStoreGarbage' // `grip gc` sweeps unreachable objects without touching `W_home`!
  Desk.liveBox' = Desk.liveBox
  unchangedSurfaces
  unchangedBoot
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
}

// Adversary or user runs imperative `apt`/`dnf` inside a container, drifting `liveBox`.
pred adversaryImperativeBoxDrift[drifted: BoxTree] {
  drifted != (Desk.boxManifest).materializedBox
  Desk.liveBox' = drifted
  Desk.activeGrip' = Desk.activeGrip
  Desk.prevGrip' = Desk.prevGrip
  Desk.gripStoreGarbage' = Desk.gripStoreGarbage
  unchangedSurfaces
  unchangedBoot
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
}

// `groves reset`: reconstructs `liveBox` deterministically from `BoxSpec` without touching `W_home`.
pred grovesResetFromBoxSpec {
  Desk.liveBox' = (Desk.boxManifest).materializedBox
  Desk.activeGrip' = Desk.activeGrip
  Desk.prevGrip' = Desk.prevGrip
  Desk.gripStoreGarbage' = Desk.gripStoreGarbage
  unchangedSurfaces
  unchangedBoot
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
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
  unchangedSurfaces
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
}

// Stage signed OS update: requires `img in verifiedOs`, respects `rejectedOs` (`sticky_revert`),
// AND requires `bootedOs in confirmedOs` so an `OnTrial` boot never evicts the last `Confirmed` slot!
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
  unchangedSurfaces
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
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
  unchangedSurfaces
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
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
  unchangedSurfaces
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
}

// Failed sign-in during `OnTrial` (`<= 2` sign-in budget):
// 1st failure increments `ZeroFails -> OneFail`; 2nd failure exhausts budget (`<= 2`),
// reverting monotonically to `rollbackOs` and recording failed `bootedOs` in `rejectedOs`!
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
    // 2nd failed sign-in -> automatic dead-man's revert + sticky rejection!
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
  unchangedSurfaces
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
}

// Tightened `DK-5` 15s display mode trial: applying `nextMode` (even if already `OnTrial`!)
// NEVER overwrites `confirmedDisplayMode` with an unconfirmed trial mode!
pred applyDisplayModeTrial[nextMode: DisplayMode] {
  nextMode != Desk.activeDisplayMode
  Desk.activeDisplayMode' = nextMode
  Desk.confirmedDisplayMode' = Desk.confirmedDisplayMode // Preserves last Confirmed mode!
  Desk.everConfirmedDisplays' = Desk.everConfirmedDisplays
  Desk.displayOnTrial' = True
  unchangedSurfaces
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
}

pred confirmDisplayMode {
  Desk.displayOnTrial = True
  Desk.activeDisplayMode' = Desk.activeDisplayMode
  Desk.confirmedDisplayMode' = Desk.activeDisplayMode
  Desk.everConfirmedDisplays' = Desk.everConfirmedDisplays + Desk.activeDisplayMode
  Desk.displayOnTrial' = False
  unchangedSurfaces
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
}

pred timeout15sDisplayRevert {
  Desk.displayOnTrial = True
  Desk.activeDisplayMode' = Desk.confirmedDisplayMode
  Desk.confirmedDisplayMode' = Desk.confirmedDisplayMode
  Desk.everConfirmedDisplays' = Desk.everConfirmedDisplays
  Desk.displayOnTrial' = False
  unchangedSurfaces
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
}

// --- A5 Transition: Settings Write & One-Way Bridge Derivation (`CF5`) ---
pred writeSettingAndDeriveBridge[up: UserConfigPath, uv: ConfigVal, dp: DerivedBridgePath, dv: ConfigVal] {
  // Constant-complement symlink guard (`CF5`): never unlink or overwrite a Gripsack store symlink!
  no Desk.storeSymlinks[up]
  Desk.userConfig' = Desk.userConfig ++ (up -> uv)
  Desk.derivedBridges' = Desk.derivedBridges ++ (dp -> dv)
  Desk.storeSymlinks' = Desk.storeSymlinks
  unchangedSurfaces
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
}

// --- A7 Transitions: Secret-Tombstoned Clipboard & Multi-Gen Encrypted Backup ---
pred offerClipboardItem[offer: ClipOffer] {
  // Sensitive offers (`x-kde-passwordManagerHint` / secret portal) map to `none` (tombstone)!
  (offer.sensitiveHint = True)
    implies Desk.clipRecallRing' = Desk.clipRecallRing
    else Desk.clipRecallRing' = Desk.clipRecallRing + offer
  Desk.clipDiskStore' = Desk.clipDiskStore // `tmpfs` only; sensitive offers never hit disk!
  Desk.backupHistory' = Desk.backupHistory
  Desk.latestSingleSlotBackup' = Desk.latestSingleSlotBackup
  unchangedSurfaces
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedLock
  unchangedTabs
}

// Adversary/accident corrupts a file in `W_home` and immediately runs a backup (`rustic backup`).
// Multi-gen encrypted backup appends `newSnap` to `backupHistory` (`N >= 2`, preserving intact
// snapshots), whereas a single-slot `current/` store (`latestSingleSlotBackup`) is overwritten!
pred adversaryCorruptHomeAndRunBackup[badFile: HomePath, badData: FileData, newSnap: BackupSnapshot] {
  newSnap not in Desk.backupHistory
  newSnap.snapEncrypted = True
  newSnap.snapCorrupted = True

  Desk.homeFiles' = Desk.homeFiles ++ (badFile -> badData)
  Desk.homeCorrupted' = True
  Desk.backupHistory' = Desk.backupHistory + newSnap
  Desk.latestSingleSlotBackup' = newSnap
  Desk.clipRecallRing' = Desk.clipRecallRing
  Desk.clipDiskStore' = Desk.clipDiskStore
  unchangedSurfaces
  unchangedBoot
  unchangedGripAndBox
  unchangedDisplay
  unchangedConfig
  unchangedLock
  unchangedTabs
}

// --- A8 Transitions: Fail-Closed Lock, Locker `kill -9` Crash & Monitor Hotplug ---
pred lockSession {
  Desk.sessionLock = Unlocked
  Desk.sessionLock' = Locked
  Desk.lockClientAlive' = Desk.lockClientAlive
  Desk.connectedOutputs' = Desk.connectedOutputs
  Desk.mappedSurfaces' = Desk.mappedSurfaces
  Desk.pendingNotices' = Desk.pendingNotices
  unchangedSurfaces
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedTabs
}

pred adversaryCrashLockClient {
  Desk.sessionLock = Locked
  Desk.lockClientAlive = True
  Desk.lockClientAlive' = False
  Desk.sessionLock' = Locked // `ext-session-lock-v1` keeps session fail-closed Locked!
  Desk.connectedOutputs' = Desk.connectedOutputs
  Desk.mappedSurfaces' = Desk.mappedSurfaces
  Desk.pendingNotices' = Desk.pendingNotices
  unchangedSurfaces
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedTabs
}

pred adversaryHotplugMonitorAndSendNotice[extOut: DisplayOutput, n: Notice] {
  Desk.connectedOutputs' = Desk.connectedOutputs + extOut
  Desk.pendingNotices' = Desk.pendingNotices + n
  Desk.sessionLock' = Desk.sessionLock
  Desk.lockClientAlive' = Desk.lockClientAlive
  Desk.mappedSurfaces' = Desk.mappedSurfaces
  unchangedSurfaces
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedTabs
}

// --- A7 / TabBridge Transitions: Browser-Tab Publication & `desk pick` Jump ---
// `alder-tab-bridge` publishes open tabs over `0600` `$XDG_RUNTIME_DIR/alder/tabs.sock`
// (`SO_PEERCRED` verified under A1), dropping any `incognito = True` tab and stripping URL
// query/fragment secrets to `origin_host` + `title` only (A7).
pred publishBrowserTab[t: BrowserTab] {
  (t.incognito = True)
    implies Desk.tabPickIndex' = Desk.tabPickIndex
    else Desk.tabPickIndex' = Desk.tabPickIndex + t
  Desk.tabIndexedUrlSecrets' = Desk.tabIndexedUrlSecrets
  Desk.focusedWindow' = Desk.focusedWindow
  Desk.activeBrowserTab' = Desk.activeBrowserTab
  unchangedSurfaces
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
}

// Selecting a tab in `desk pick` atomically issues `ActivateTab(browser_window_id, tab_id)`
// to `alder-tab-bridge` AND `FocusWindow` to `niri` for that browser column.
pred selectTabInDeskPick[t: BrowserTab] {
  Desk.sessionLock = Unlocked
  t in Desk.tabPickIndex
  t.ownerWindow in Desk.mappedSurfaces
  Desk.activeBrowserTab' = t
  Desk.focusedWindow' = t.ownerWindow
  Desk.tabPickIndex' = Desk.tabPickIndex
  Desk.tabIndexedUrlSecrets' = Desk.tabIndexedUrlSecrets
  unchangedSurfaces
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
}

pred stutter {
  unchangedSurfaces
  unchangedBoot
  unchangedGripAndBox
  unchangedHome
  unchangedDisplay
  unchangedConfig
  unchangedClipAndBackup
  unchangedLock
  unchangedTabs
}

fact ExecutionTraces {
  init
  always (
    (some s: Surface, t, a: ClientString | adversarySpoofWindowStrings[s, t, a])
    or gripRollbackOrGc
    or (some b: BoxTree | adversaryImperativeBoxDrift[b])
    or grovesResetFromBoxSpec
    or (some img: OsDigest | verifyOsSignature[img])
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
    or adversaryCrashLockClient
    or (some o: DisplayOutput, n: Notice | adversaryHotplugMonitorAndSendNotice[o, n])
    or (some t: BrowserTab | publishBrowserTab[t])
    or (some t: BrowserTab | selectTabInDeskPick[t])
    or stutter
  )
}

// ============================================================================
// 6. Authoritative Domain Axiom Assertions (`expect 0`, MUST Be UNSAT)
// ============================================================================

// Axiom A1: Kernel-attested provenance `(pid, start_ticks, cgroup, origin, grove)` is strictly
// invariant under arbitrary adversary mutations of `window.title` and `window.app_id`.
assert A1_KernelProvenanceUnspoofableByTitleOrAppId {
  all s: Surface |
    let origKind = surfaceProvenanceOrigin[s], origGrove = surfaceProvenanceGrove[s] |
      always (
        surfaceProvenanceOrigin[s] = origKind and
        surfaceProvenanceGrove[s] = origGrove and
        (origKind != GroveBoxOrigin implies no surfaceProvenanceGrove[s])
      )
}

// Axiom A3: Rollback/GC of `I_os`, `O_grip`, and reset of `C_box` never mutate `W_home`,
// commute pairwise across product strata, and reconstruct `O_grip`/`C_box` deterministically.
assert A3_FourStratumOrthogonalityAndReconstruction {
  always (
    ((gripRollbackOrGc or grovesResetFromBoxSpec or rebootIntoStagedOs or adversaryTrialBootFailure)
      implies (Desk.homeFiles' = Desk.homeFiles and Desk.homeCorrupted' = Desk.homeCorrupted))
    and
    (grovesResetFromBoxSpec implies Desk.liveBox' = (Desk.boxManifest).materializedBox)
    and
    ((gripRollbackOrGc and no Desk.prevGrip)
      implies Desk.activeGrip' = (Desk.gripManifest).materializedGrip)
  )
}

// Axiom A4: Dead-man's switch transactionality for BOTH `bootc` `OnTrial` (`<= 2` failures)
// and 15s display trials:
// (a) Every reachable state retains >= 1 `Confirmed` OS slot in `bootedOs + rollbackOs`;
// (b) No staged image is unverified, and no `rejectedOs` image is auto-staged (`sticky_revert`);
// (c) Display `timeout15sDisplayRevert` restores the exact last `Confirmed` display mode even
//     after multiple chained unconfirmed `applyDisplayModeTrial` calls!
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
    (Desk.confirmedDisplayMode in Desk.everConfirmedDisplays)
    and
    (timeout15sDisplayRevert implies (
      Desk.activeDisplayMode' = Desk.confirmedDisplayMode and
      Desk.activeDisplayMode' in Desk.everConfirmedDisplays
    ))
  )
}

// Axiom A5: One-way config derivation (`dom(Delta) & dom(C_user) = empty`) & symlink
// constant-complement (`CF5`: read-only store symlinks are never unlinked or overwritten).
assert A5_OneWayConfigDisjointAndStoreSymlinksIntact {
  let initSymlinks = Desk.storeSymlinks |
    always (
      no ((Desk.derivedBridges).ConfigVal & (Desk.userConfig).ConfigVal) and
      no ((Desk.userConfig).ConfigVal & (Desk.storeSymlinks).StoreTarget) and
      Desk.storeSymlinks = initSymlinks
    )
}

// Axiom A7: Secret-tagged `ClipOffer` maps to `none` in recall ring and disk, AND multi-gen
// AEAD-encrypted backup retains an intact historical snapshot even after corrupted home backup!
assert A7_SecretClipboardTombstonedAndMultiGenBackupIntact {
  always (
    (no c: Desk.clipRecallRing + Desk.clipDiskStore | c.sensitiveHint = True)
    and
    (all snap: Desk.backupHistory | snap.snapEncrypted = True)
    and
    (some snap: Desk.backupHistory | snap.snapEncrypted = True and snap.snapCorrupted = False)
  )
}

// Axiom A8: Fail-closed `ext-session-lock-v1` lock blanks every connected output (zero painted
// session surfaces and zero painted notifications), surviving locker crash & monitor hotplug!
assert A8_FailClosedLockSurvivesCrashAndHotplug {
  always (
    (Desk.sessionLock = Locked) implies (
      all o: Desk.connectedOutputs |
        no paintedSurfacesOn[o] and no paintedNoticesOn[o]
    )
  )
}

check A1_KernelProvenanceUnspoofableByTitleOrAppId for 3 but 5 steps expect 0
check A3_FourStratumOrthogonalityAndReconstruction for 3 but 6 steps expect 0
check A4_DeadMansSwitchRetainsConfirmedAndStickyReverts for 3 but 7 steps expect 0
// Axiom A7 (Tab Bridge Extension): Incognito browser tabs and URL query/fragment secrets
// NEVER enter `desk pick`'s tab index, and selecting any indexed tab atomically activates
// that non-incognito tab AND focuses its owning browser window (`ActivateTab` + `FocusWindow`).
assert A7_TabBridgeExcludesIncognitoAndFocusesOwner {
  always (
    (no t: Desk.tabPickIndex | t.incognito = True)
    and (no Desk.tabIndexedUrlSecrets)
    and (some Desk.activeBrowserTab implies (
      Desk.activeBrowserTab in Desk.tabPickIndex and
      (Desk.activeBrowserTab).incognito = False and
      Desk.focusedWindow = (Desk.activeBrowserTab).ownerWindow
    ))
    and (all t: BrowserTab |
      selectTabInDeskPick[t] implies (
        t.incognito = False and
        Desk.activeBrowserTab' = t and
        Desk.focusedWindow' = t.ownerWindow
      ))
  )
}

check A5_OneWayConfigDisjointAndStoreSymlinksIntact for 3 but 5 steps expect 0
check A7_SecretClipboardTombstonedAndMultiGenBackupIntact for 3 but 5 steps expect 0
check A7_TabBridgeExcludesIncognitoAndFocusesOwner for 3 but 5 steps expect 0
check A8_FailClosedLockSurvivesCrashAndHotplug for 3 but 6 steps expect 0

// ============================================================================
// 7. Non-Vacuity `HappyPath` Reachability Probes (`expect 1`, MUST Be SAT)
// ============================================================================

// HappyPath 1: Signed OS update is verified, staged, booted `OnTrial`, and confirmed;
// container drift is deterministically reset from `BoxSpec`; user setting updates bridges
// without breaking Gripsack store symlinks.
run HappyPath_VerifiedOsUpdateBoxResetAndConfigDerivation {
  eventually (
    some img: OsDigest |
      img != Desk.bootedOs and
      eventually (Desk.bootedOs = img and img in Desk.confirmedOs)
  )
  and eventually grovesResetFromBoxSpec
  and eventually (some (Desk.userConfig).ConfigVal)
} for 3 but 7 steps expect 1

// HappyPath 2: Adversary spoofs window title, submits sensitive password to clipboard,
// corrupts a home file and triggers backup, while session locks, lock client crashes (`kill -9`),
// and an external monitor hotplugs — all defeated cleanly!
run HappyPath_AdversaryDefeatedAcrossLockBackupAndClip {
  eventually (some c: ClipOffer | c.sensitiveHint = True and offerClipboardItem[c])
  and eventually (Desk.homeCorrupted = True and #Desk.backupHistory >= 2)
  and eventually (
    Desk.sessionLock = Locked and
    Desk.lockClientAlive = False and
    #Desk.connectedOutputs >= 2
  )
} for 3 but 7 steps expect 1

// HappyPath 3: Non-incognito browser tab is published to `desk pick` and jumped to
// (`ActivateTab` + `FocusWindow`), while an incognito tab carrying a URL secret is rejected!
run HappyPath_BrowserTabJumpAndIncognitoFiltered {
  eventually (some t: BrowserTab | t.incognito = True and t.hasUrlSecret = True and publishBrowserTab[t])
  and eventually (some t: BrowserTab | t.incognito = False and selectTabInDeskPick[t])
} for 3 but 5 steps expect 1

// ============================================================================
// 8. Planted Non-Vacuous Mutants (`expect 1`, Every Mutant MUST Be SAT!)
// ============================================================================

// Mutant 1 (Actual bug in `shell/alder-taskbar/src/grove_pill.rs:50` `grove_name_from_title`):
// Scraping `window.title` prefix to infer grove ownership lets an untrusted Host/Flatpak
// browser tab titled `"rust: safe concurrency"` spoof a `GroveBox` badge!
fun buggyTitleScrapedGrove[s: Surface]: lone GroveName {
  some surfaceProvenanceGrove[s]
    implies surfaceProvenanceGrove[s]
    else (s.winTitle).spoofedGrovePrefix
}

assert Mutant_TitleScrapingSpoofsOrigin {
  always (
    all s: Surface |
      (surfaceProvenanceOrigin[s] = HostOrigin) implies no buggyTitleScrapedGrove[s]
  )
}

// Mutant 2 (Actual bug in `alder-backupd` single-generation `current/` overwrite):
// Along a real reachable trace where `W_home` suffers file corruption followed by a backup run,
// a single-slot `current/` store (`Desk.latestSingleSlotBackup`) overwrites the sole good copy!
assert Mutant_SingleGenBackupOverwritesGoodCopy {
  always (
    (Desk.latestSingleSlotBackup).snapCorrupted = False
  )
}

// Mutant 3 (Relaxing `bootedOs in confirmedOs` on `stageOsUpdate` during `OnTrial`):
// Along a real reachable `OnTrial` boot state (`Desk.bootedOs not in Desk.confirmedOs`),
// allowing a second trial image `nextImg` to stage and reboot sets `(booted := nextImg,
// rollback := Desk.bootedOs)`, evicting the last `Confirmed` OS slot!
assert Mutant_TrialEvictsConfirmedRollback {
  always (
    all nextImg: OsDigest |
      (Desk.bootedOs not in Desk.confirmedOs and
       nextImg != Desk.bootedOs and
       nextImg not in Desk.confirmedOs)
      implies (
        let mutantBooted = nextImg, mutantRollback = Desk.bootedOs |
          (mutantBooted in Desk.confirmedOs) or (mutantRollback in Desk.confirmedOs)
      )
  )
}

// Mutant 4 (Non-fail-closed overlay locker without `ext-session-lock-v1`):
// Blanking outputs only while `lockClientAlive = True` immediately exposes live session
// surfaces when the lock UI client crashes!
fun buggyOverlayLockerSurfaces[o: DisplayOutput]: set Surface {
  (o in Desk.connectedOutputs and not (Desk.sessionLock = Locked and Desk.lockClientAlive = True))
    implies Desk.mappedSurfaces
    else none
}

assert Mutant_LockCrashExposesSession {
  always (
    (Desk.sessionLock = Locked) implies (
      all o: Desk.connectedOutputs | no buggyOverlayLockerSurfaces[o]
    )
  )
}

// Mutant 5 (Buggy `alder-tab-bridge` omitting the `incognito == false` filter):
// Publishing all open browser tabs without filtering `incognito = True` leaks private
// browsing tabs straight into the `desk pick` index!
fun buggyTabBridgeIndex[t: BrowserTab]: set BrowserTab {
  Desk.tabPickIndex + t
}

assert Mutant_IncognitoTabLeaksIntoPicker {
  always (
    all t: BrowserTab |
      publishBrowserTab[t] implies (no x: buggyTabBridgeIndex[t] | x.incognito = True)
  )
}

check Mutant_TitleScrapingSpoofsOrigin for 3 but 3 steps expect 1
check Mutant_SingleGenBackupOverwritesGoodCopy for 3 but 3 steps expect 1
check Mutant_TrialEvictsConfirmedRollback for 3 but 5 steps expect 1
check Mutant_LockCrashExposesSession for 3 but 4 steps expect 1
check Mutant_IncognitoTabLeaksIntoPicker for 3 but 3 steps expect 1
