# Step 4 Verification & Step 5 `tauten` 3.0 Ring-0 Plan

> **Scope:** Documents the verified Step 4 model suite (`models/reset-2027/`) and the concrete Step 5 migration plan for `alder-update-kernel`, `alder-lock-kernel`, and `tauten` 3.0 (`#1604`).

## 1. Step 4 Verification Suite (`models/reset-2027/`)

### 1.1 Pure Static Relational Alloy 6 Model (`models/reset-2027/AlderReset.als`)

Retires the withdrawn `AlderDesktop.als`, uncalibrated temporal `UpdateLife.als`, and vacuous `SessionLock.als`. Enforces:

- **`O1` — Digest-Pinned Update & Rollback Safety:**
  - `StageMatchesVerifiedDigest`: `Registry.tag` may move freely between `Fetch` and `Stage`; staging MUST install only the exact verified digest, verified post-stage, and NEVER promote an unverified image.
  - `RollbackPreservesKnownGood`: Trial or pre-greeter `Dark` failure always leaves a confirmed known-good deployment booted or queued for immediate rollback.
- **`O2` — Fail-Closed Session Lock (Zero `Bridged`/`RequestsArrive` Assumptions):**
  - `NoUnauthKeyReachesClosedSession`: Per-step key delivery (not monotonic per-person history) MUST be empty whenever the session is `Locked`, `Blanked`, in pre-greeter `Dark`, or when `alder-lockd` is dead/unreachable.
  - `LockdDeathStaysFailClosed`: Killing `alder-lockd` while locked or with a pending lock request transitions the compositor gate fail-closed and keeps screen content hidden.
- **`O3` — Displays & Settings Faithfulness:**
  - `DisplayOrSettingDriftNeverSettled`: Any unreadable, unapplied, or mismatched display arrangement or setting is surfaced as `degraded`, never reported `settled`, and has an enabled recovery step.
- **Mechanical Audit Gate:** `assay inspect models/reset-2027/AlderReset.als --manifest models/reset-2027/AlderReset.assay.toml` exits with **0 findings**, and `alloy-capped exec` returns `UNSAT` for every `check` and `SAT` for every scenario `run`.

### 1.2 Standalone Executable Rust World (`models/reset-2027/rust-world/`)

Isolated `[workspace]` design sketch (`#![forbid(unsafe_code)]`) verifying the cleaved two-daemon protocol before Step 5 crate wiring:

- **`W9` Independent Reference Oracle:** Checks update integrity, rollback preservation, fail-closed input/display gating, and display/setting fidelity strictly from durable/observed state without invoking engine decision functions.
- **Truly Exhaustive Small-Scope BFS:** State keys exclude step budgets; counts `depth_pruned` before skipping; asserts `depth_pruned == 0 && !bound_hit && exhausted == true`, paired with a negative cutoff test proving a finite cap trips `depth_pruned > 0 && !exhausted`.
- **10,000-Schedule `proptest`:** Exercises arbitrary interleavings of registry tag swaps between `Fetch` and `Stage`, boot health failures (including pre-greeter `Dark`), `alder-lockd` `SIGKILL` death, multi-typist per-step key routing (including repeat typists), and display/setting drift + revert.
- **7+ Honest `W5` Standing Single-Bug Mutants:** Each mutant trips its own dedicated `Violation` (or `FROE-F001`):
  1. `BootcRePullsLiveTag` -> `Violation::UnverifiedImageStaged`
  2. `SkipPostStageDigestVerify` -> `Violation::PostStageDigestMismatch`
  3. `RollbackDropsLastKnownGood` -> `Violation::KnownGoodDeploymentLost`
  4. `LockdDeathDropsLockRequest` -> `Violation::FailOpenOnLockdDeath`
  5. `PreGreeterDarkLeaksKey` -> `Violation::UnauthKeyLeakInClosedState`
  6. `DisplayDriftReportedSettled` -> `Violation::DriftReportedSettled`
  7. `UndeclaredHomeWrite` -> refused by real `froe check --strict-hubs --facts` with `FROE-F001`
- **`W8` Real `TracedFs` + `froe check --strict-hubs --facts`:** Replays real filesystem operations for both `alder-updated` and `alder-lockd` on temporary directories, emits JSONL observed facts, and verifies `0` errors and `0` warnings under `froe check --strict-hubs --facts`, plus refuses a planted `~/.config/` write with `FROE-F001`.

## 2. Step 5 `tauten` 3.0 Ring-0 Migration Plan

When the owner unparks Alder and signs the charter amendment, Step 5 upgrades `alder` from `tauten` `v2.1.0` (`tauten.v2.toml`) to `tauten` 3.0 (`#1604`) along two clean Ring-0 leaf kernels:

### 2.1 Ring-0 Pure `#![no_std]` Leaf Kernels

| Crate | Role | `tauten` 3.0 Ring-0 Constraints |
|---|---|---|
| `crates/alder-update-kernel` | Pure transition kernel for `alder-updated` (`O1`, `O3`) | `#![no_std]`, `#![forbid(unsafe_code)]`, zero Cargo dependencies, zero `build.rs`, zero Cargo `features`, zero `#[cfg(...)]` in `src/`. Replace `alloc::vec::Vec` with fixed-capacity sorted slices (`[Digest; MAX_RECORDS]` + `usize` len) and plain functions using only `while` + `match` + sorted slices so every transition is Lean-translatable (`K1`–`K4`). Adds explicit `PostStageVerified { staged: Digest }` and `BootCounterTripped { dark_boots: u8 }` events closing `#1598`, `#1584`, `#1588`, `#1369`. |
| `crates/alder-lock-kernel` (new) | Pure transition kernel for `alder-lockd` (`O2`, `O3`) | `#![no_std]`, `#![forbid(unsafe_code)]`, zero Cargo dependencies, zero `build.rs`, zero Cargo `features`, zero `#[cfg(...)]` in `src/`. Plain functions (`while` + `match` + sorted slices) deciding fail-closed gate transitions (`Open`, `Blanked`, `Locked`, `Dark`, `FailClosedHelperDead`), per-step typist key routing, PAM/root unlock authority (`D4c`), and display/setting fidelity (`Settled` vs. `Degraded` + 15-second trial revert `#1553`, `#1599`, `#1600`). |

### 2.2 Adapter Wiring (Ring-1 / Ring-2)

1. **`services/alder-updated/src/bootc.rs` (`#1598`):**
   - Replace `bootc upgrade --quiet` in `stage(&mut self, image: &ImageDigest)` with digest-pinned `bootc switch --quiet <origin.image>@<image>` (or `bootc switch` with pinned digest ref).
   - Immediately run `bootc status --format=json` post-stage and verify `status.staged.image.imageDigest == image.as_str()` and `status.signature == Signature::ContainerPolicy`; if mismatch, roll back/cancel staging and return `PortError::Refused`.
2. **`services/alder-updated/src/service.rs` & systemd boot-health units (`#1584`, `#1588`, `#1369`):**
   - Emit `BootConfirmed` once the graphical desk reaches ready state; wire bootloader strike counter for pre-greeter `Dark` images; restore prior record state on `CancelRollback`.
3. **`shell/alder-lockd/src/main.rs` (`#1599`, `#1600`):**
   - Persist runtime fail-closed gate state under `/run/alder-lockd/lock-state.json` via atomic temp-file + `fsync` + `rename`.
   - Stop swallowing `ScreenSaver.Lock` errors; retry with bounded backoff and signal compositor fail-closed lock state.
   - Configure KWin/compositor watchdog so `alder-lockd` death (`SIGKILL`) holds the session locked/blanked rather than dropping pending lock requests.
4. **Workspace `tauten` 3.0 Config (`#1604`):**
   - Replace `tauten.v2.toml` with `tauten.toml` v3 declaring Ring-0 kernels (`alder-update-kernel`, `alder-lock-kernel`) with `K1`–`K4` verification obligations, fail-closed `check` (no missing facts or unmapped members), and `TAU-I001` definition-joined resolution.
   - Enforce `froe check --strict-hubs --facts` on both `alder-updated.froe.toml` and `alder-lockd.froe.toml` plus `froe seam` against `gripsack` in CI.
