# Step 2: World Charter Amendment (2027 Reset)

> **Status:** Proposed amendment to `docs/world-charter.md` (accepted provisionally on 1 January 2027). Unmerged and unsigned; no change takes force until signed by the owner below.

## 1. Why This Amendment Is Required

An independent soundness audit of the prior models (`UpdateLife.als` and `SessionLock.als`) and shipped daemon code (`services/alder-updated/src/bootc.rs`, `shell/alder-lockd/src/main.rs`) established three root defects that invalidated prior model evidence for `O1`, `O2`, and `O3`:

1. **Live-tag TOCTOU in update staging (`O1`):** `services/alder-updated/src/bootc.rs:242-246` ignores the verified `image: &ImageDigest` parameter and executes `bootc upgrade --quiet`, re-pulling the mutable registry tag between `Fetch` and `Stage`. The prior model assumed `Stage` installed the checked digest instead of modeling `Registry.tag` moving between `Fetch` and `Stage`.
2. **Vacuous lock verification & fail-open bridge (`O2`):** `shell/alder-lockd/src/main.rs:45,103` runs as a user-killable process (`Q2`) and logs-and-drops `ScreenSaver.Lock` errors (`tracing::warn!`). `SessionLock.als` hid both defects behind `Bridged`/`RequestsArrive` premises (allowing checks to pass even when locking never happened), tracked typing with a monotonic per-person `Session.typed` set (ignoring a person who typed before lock), and omitted screen blanking altogether.
3. **Charter and world omissions (`O1`, `O2`, `O3`):** `fix/alloy-foundations` carried a stale `draft` charter; `O3` promised displays and settings coverage while prior models omitted both; `UpdateLife.als` was uncalibrated, relied on unbuilt `HealthReports`, excluded pre-greeter `Dark` images (`D3c`), checked step-0 `eventually`, and assumed a single long-lived machine.

## 2. Row-by-Row Disposition vs. `docs/world-charter.md`

| Charter Section / Row | Existing Status (`docs/world-charter.md`) | Audit Finding | Reset Disposition |
|---|---|---|---|
| **Header / Status** | Accepted provisionally 1 Jan 2027 (`main`); stale `draft` on `fix/alloy-foundations` | Drift between branch and `main`; D1–D6 still open | Rebase all verification work on `main`; present explicit amendment + signature block for D1–D6 below. |
| **Sec 1: Entities & Actors** | Monolithic OS list assuming one long-lived machine | Conflates host OS, session gate, and `$HOME`; single-host assumption | Cleave into two single-boundary host planes (`alder-updated` and `alder-lockd`), zero writes to `~` (`gripsack` owns `$HOME`), and mark OS deployments/records as machine-local per host. |
| **O1: Update Integrity** | Never start an unverified digest; failed trial gives way (`D2`, `D3`) | `bootc.rs:246` re-pulls live tag; `UpdateLife.als` uncalibrated, assumes unbuilt `HealthReports`, excludes `Dark`, step-0 `eventually` | **Amended:** (a) Stage MUST pin exact digest (`bootc switch <image>@sha256:...`) and perform mandatory **post-stage digest + signature verification** against `bootc status --format=json` before announcing readiness; `Registry.tag` may move freely between `Fetch` and `Stage`. (b) Pre-greeter `Dark` images and failed trials MUST roll back automatically to a preserved known-good booted deployment without assuming unbuilt `HealthReports`. |
| **O2: Session Lock** | Locked session shows no content, accepts no input; lock request never lost (`D4`, `Q2`) | `Bridged`/`RequestsArrive` vacuity; `alder-lockd` death & dropped error; monotonic `typed`; unmodeled blanking & `Dark` | **Amended:** Drop `Bridged`/`RequestsArrive` assumptions permanently. Model `alder-lockd` death (`SIGKILL` / bus failure) as an explicit adversarial step; compositor/lock-gate MUST remain **fail-closed** (no session content visible, screen blanked, zero unauthenticated per-step keys delivered) across locked, blanked, pre-greeter `Dark`, and dead-`alder-lockd` states. Track typist input **per step**, not monotonically per person. |
| **O3: Controllability & Faithfulness** | Way back from updates, sign-in, displays, settings (`D5`, `D6`) | Prior models omitted displays and settings entirely | **Amended:** Explicitly model **displays & settings faithfulness**: any unreadable, unapplied, or drifted display/setting state MUST be reported as `degraded` (never `settled`), with an enabled recovery transition (15-second display revert or last-known-good fallback) returning to a working, re-runnable state. |
| **Sec 3a: D1 (World scope)** | Proposed `(a)`, contested | Missing `Dark`, blanking, lockd death, display/setting state | **Proposed amendment:** Accept cleaved two-plane world (`alder-updated` + `alder-lockd`) with zero `$HOME` overlap. |
| **Sec 3a: D2 (Which image may start)** | Proposed `(b)` verified digest only, contested | `bootc.rs` violated `(b)` via live tag | **Keep `(b)` and enforce mechanically:** digest-pinned `bootc switch <ref>@sha256:...` + post-stage `bootc status` digest check. |
| **Sec 3a: D3 (Who leaves failed trial)** | Proposed `(c)` auto-rollback incl. pre-greeter `Dark`, contested | Prior model dropped `Dark` (`Broken - Dark`) and relied on unbuilt `HealthReports` | **Keep `(c)` and model explicitly:** boot-counter / bootloader trial rollback covers `Dark` images that never reach the greeter; last known-good booted deployment is always retained on disk. |
| **Sec 3a: D4 (What ends a lock)** | Proposed `(c)` password or root unlock only, contested | Unmodeled `alder-lockd` crash left session exposed | **Keep `(c)` + fail-closed gate:** only PAM authentication or root emergency unlock clears `Locked`; `alder-lockd` death never clears `Locked` or `Blanked`. |
| **Sec 3a: D5 (Recovery tools)** | Proposed `(b)` terminal/text console + password, contested | Broken locker vs. console reachability | **Keep `(b)`** with explicit `degraded` reporting and display auto-revert without needing a terminal for display misconfiguration. |
| **Sec 3a: D6 (Back to what)** | Proposed `(b)` working + re-runnable, contested | Trial-stuck state (`#1584`) blocked future updates | **Keep `(b)`:** confirmation or rollback always restores an `Idle`/re-runnable update state and a `settled` display/setting state. |
| **Sec 5: Retired Models** | `models/relational/AlderDesktop.als` withdrawn; `UpdateLife.als` / `SessionLock.als` unmerged | Uncalibrated / vacuous | Retire all prior temporal Alloy models; supersede with pure static `models/reset-2027/AlderReset.als` (`assay` 0 findings) + executable Rust world `models/reset-2027/rust-world/`. |

## 3. Amended Objectives (Concise Normative Clauses)

- **O1.DigestPinnedStage:** Staging MUST install only the exact digest fetched and signature-verified under `ContainerPolicy`; a registry tag swap between `Fetch` and `Stage` MUST be detected by post-stage verification and MUST NEVER leave an unverified digest staged for boot.
- **O1.KnownGoodRollback:** Every staged transition and every trial or pre-greeter `Dark` boot failure MUST preserve a known-good booted deployment as rollback target and automatically revert to it on boot-health failure.
- **O2.FailClosedInputAndScreen:** While the session is `Locked`, `Blanked`, in pre-greeter `Dark`, or while `alder-lockd` is dead/unreachable after a lock request or active lock, ZERO per-step keystrokes from any unauthenticated typist (including a user who typed earlier) may reach the session, and ZERO session content may be displayed.
- **O2.NoSilentLockDrop:** No assumption of helper liveness (`Bridged`/`RequestsArrive`) is permitted; lock-helper failure MUST transition the compositor gate fail-closed and surface degraded telemetry rather than silently ignoring lock requests.
- **O3.DisplaysAndSettingsFaithfulness:** Any unreadable, partially applied, or drifted display arrangement or host setting MUST be reported as `degraded`, NEVER `settled`, and MUST expose an enabled recovery path (such as display trial revert or config rollback) back to a `settled`, re-runnable state.

## Owner Signature Block

| Item | Proposed Resolution | Owner Decision |
|---|---|---|
| Charter Amendment (O1, O2, O3) | Accept amended clauses above | _pending_ |
| D1 (Cleaved two-plane world) | Accept `alder-updated` + `alder-lockd` split | _pending_ |
| D2 (Digest-pinned stage + post-stage check) | `(b)` enforced mechanically | _pending_ |
| D3 (Auto-rollback incl. pre-greeter `Dark`) | `(c)` with boot counter + preserved known-good | _pending_ |
| D4 (Unlock authority + fail-closed gate) | `(c)` PAM or root only; dead helper stays fail-closed | _pending_ |
| D5 (Recovery medium) | `(b)` terminal/console + auto-revert for displays | _pending_ |
| D6 (Recovery target) | `(b)` working session + operation re-runnable | _pending_ |

- **Signed by:** _pending_
- **Date:** _pending_
- **Reference:** _pending_
