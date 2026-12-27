---
rfc: "2026-12-27-core-verification-and-fileops-hardening"
title: "Targeted formal verification for data-safety kernels, and pragmatic fileops and backup hardening"
status: draft
implementation: not-started
authors:
  - Gemini
created: 2026-12-27
updated: 2026-12-27
issue: https://github.com/alderlinux/alder/issues/1516
milestone: "Phase 0: prove it"
supersedes: []
superseded_by: []
blocked_on:
  - "Owner: confirm narrowing Lean 4 / Aeneas proof scope strictly to data-safety and boot-safety kernels (question 1)"
  - "Owner: confirm backup deduplication hardening strategy (content hash vs ctime+inode+size+mtime, question 2)"
---

# RFC: Targeted formal verification for data-safety kernels, and pragmatic fileops and backup hardening

This RFC aligns Alder's verification strategy and file/backup implementation with two owner principles: (1) formal verification targets high-stakes data-safety and boot-safety core crates—never UI or low-blast-radius presentation logic—and (2) Ring 2 adapters reuse battle-tested Linux syscalls and Rust crates ("shoulders of giants") wherever doing so eliminates bugs or maintenance without sacrificing Alder's user experience or guarantees.

## Summary and motivation

An audit of `crates/kernel/`, `crates/alder-fileops*`, `crates/alder-backup*`, and [docs/verification.md](../verification.md) surfaced four concrete findings:

1. **Formal verification scope was spread too wide and slightly rounded up in docs.** `docs/verification.md` lists Lean 4 proofs as targets across UI-adjacent models (`alder-kernel` taskbar window list, `alder-notifyd` notifications) and marks several Groves (`P1`–`P8`) and Notifications (`N1`–`N7`) rows as `Proved` even though no `proofs/` or `models/` directory exists yet. Meanwhile, the highest-consequence failure modes—**crash-consistency during atomic saves, copies, backups, and OS updates**—require model checking (TLA+) and bounded Rust verification (Kani), not just pure-function Lean proofs.
2. **`alder-fileops` already makes the right GIO/GVFS split—but local-disk ops still pay GIO overhead and a TOCTOU race.** `alder-fileops-gio` rightly delegates SMB/SFTP/WebDAV/NFS/FTP, MTP/gphoto2 devices, `FileMonitor`, `recently-used.xbel`, and `g_file_trash` to GIO/GVFS, while bypassing GIO for `fsync`, `create_like`, dead-writer `StageId` sweeping, ostree `/sysroot` protection, and Grove Trashes. However, `GioFs::rename` on local paths still implements `RenameMode::NoReplace` as `exists()` followed by `move_()` (a recorded TOCTOU race), whereas `alder-backup-fs` already uses `rustix` directly for atomic `renameat2`.
3. **`alder-backup` has two edge-case data-integrity gaps.** Hard-link deduplication (`unchanged()`) compares only `(size, mtime, mode)` (so a same-size, same-mtime edit can silently hard-link stale bytes), and `alder-backupd` does not hold a cross-process lock file on the backup destination folder against concurrent runs.
4. **Targeted crate reuse can trim non-differentiating code.** `alder-fileops/src/search_walk.rs` (478 LOC) reimplements `.gitignore`-aware directory traversal that `ignore` (ripgrep's walker) already solves battle-tested, while Alder's value lies in `End::accounts_for` coverage accounting.

Outside this RFC: replacing `alder-fileops-kernel` or `alder-fileops` with `cosmic-files` or raw GIO `g_file_copy` (rejected below—both would lose capability permits, non-blocking conflict handling, Grove Trashes, and fault-injected testing) and monorepo crate consolidation (handled in a separate RFC after the monorepo audit).

## Observable behaviour

**For the user:**
- Local file renames and non-replacing moves cannot race and clobber a file created concurrently at the destination.
- Home backups never silently skip a same-size, same-mtime modification and refuse concurrent writes to the same destination folder cleanly instead of racing on `.incoming`.
- No change to Files, Editor, Groves, or Backup UI behavior.

**For maintainers and verification receipts:**
- `docs/verification.md` states the actual current status of every claim without rounding up (distinguishing `Proved` from `Planned (Lean 4)` / `Property-tested` / `Bounded-checked (Kani)` / `Modelled (TLA+)`).
- Every high-stakes data-safety and boot-safety boundary is matched to the verification tool built for its failure class.

## Claims and acceptance tests

### Verification tool-to-target matrix

| Tool | Target Crates / Modules | Claims Covered | Why This Tool |
| --- | --- | --- | --- |
| **Lean 4 (Charon + Aeneas)** | `crates/kernel/alder-update-kernel` (431 LOC)<br>`crates/kernel/groves-kernel` (`lifecycle.rs` + `rebuild.rs`, 574 LOC)<br>`crates/alder-fileops-kernel` (1,323 LOC, after replacing `BTreeMap`/`BTreeSet` in `plan.rs` with `Vec`/slices) | U1–U6 (never stage unverified, never drop known-good, rollback sticky)<br>P1–P8, GB1 (never delete home without permit, rebuild never replaces)<br>F1–F7, F10 (no silent overwrite, move conserves, trash is not delete) | Pure `no_std`, total state machines with catastrophic blast radius if wrong. `alder-kernel` (taskbar) and `alder-notifyd` stay on `proptest` + mutants instead of Lean. |
| **TLA+ (TLC)** | `alder-fileops::save` + `GioFs::copy` + `staged.rs`<br>`alder-backup` + `alder-backup-fs` (`RENAME_EXCHANGE`)<br>`alder-update-kernel` + `bootc` + boot-health rollback<br>`alder-fileops::journal::rename_many` | Crash-consistency under power loss, PID reuse during staged-copy sweep, concurrent editors/writers, stale `.incoming` recovery, mid-batch rename cycles | Pure step functions cannot model crash/restart interleavings or concurrent filesystem actors. |
| **Kani** *(immediate, zero translation layer)* | `alder-fileops::details` (mode round-trip)<br>`alder-fileops::archive::confine`<br>`alder-fileops::staged::StageId::judge`<br>`alder-fileops::trash::expires`<br>Bounded `alder-fileops-kernel` & `alder-update-kernel` | F15 (exhaustive over all 4,096 Unix modes), F11/F18 (zip/tar-slip & 1 GiB bomb bounds), dead-writer judge safety, F14 overflow-free expiry | Runs directly on shipped Rust today with no Aeneas subset rewrite required; immediate bridge while Lean toolchain (#78) comes online. |
| **Loom** *(narrow concurrency)* | `alder-backupd/src/engine.rs` (`Arc<Mutex<Shared>>`, `pump()`, cancel, idle exit)<br>`alder-fileops-gio` (`Canceller`, `LostPlaces`, monitor stop) | Deadlock-free cancellation, no lost wakeups, no idle-exit race against an arriving D-Bus request | Rings 0–1 are single-threaded sans-IO; Loom only pays off on these specific Rust mutex/atomic coordination seams. |

### New hardening claims

| Claim | Statement | How |
| --- | --- | --- |
| FH1 `local_noreplace_atomic` | On local POSIX filesystems, `RenameMode::NoReplace` uses `renameat2(RENAME_NOREPLACE)` so a concurrent creation at the target fails with `AlreadyExists` and never overwrites. | Tested with real filesystem + race test on ext4/btrfs |
| FH2 `backup_dedup_sound` | `alder-backup` never hard-links a previous backup file whose contents changed at the same size and mtime (verified via inode + ctime + size + mtime, or content hash when configured/ambiguous). | Property-tested + edge test writing same-size file with preserved mtime |
| FH3 `backup_dest_exclusive` | Two `alder-backupd` instances (or processes) targeting the same backup destination cannot run concurrently; the second fails cleanly with a typed busy error without touching `.incoming` or `current`. | Edge test with two processes holding/contending on the destination flock |
| FH4 `verification_truthful` | Every row in `docs/verification.md` marked `Proved` or `Modelled` points to a checked-in, CI-verified Lean 4 theorem or TLA+ spec; unproved targets are labelled `Property-tested` or `Planned`. | Enforced by `cargo xtask claims` |

## Design and boundaries

### 1. Local POSIX path in `alder-fileops-gio` (Ring 2)

- Keep GIO/GVFS for remote URIs (`smb`, `sftp`, `https`, `nfs`, `ftp`), `GVolumeMonitor` (`devices.rs`), `FileMonitor` (`watch.rs`), `recently-used.xbel` (`recents.rs`), and `g_file_trash`.
- Route local-filesystem `Tree` operations (`rename`, `stat`, `create_folder`, `remove`, `read`) through `std::fs` + `rustix` (matching `alder-backup-fs`), using `rustix::fs::renameat_with(..., RenameFlags::NOREPLACE)` for `RenameMode::NoReplace` and eliminating the existing `exists()` + `move_()` TOCTOU window.
- Evaluate replacing the `.gitignore` walk internals of `crates/alder-fileops/src/search_walk.rs` with the `ignore` crate (checking `deny.toml` licences—MIT/Unlicense, already compatible) while preserving the `Search` port and `End::accounts_for` (FL8) contract.

### 2. Backup edge hardening (`alder-backup`, `alder-backup-fs`, `alder-backupd`)

- **Destination lock:** Acquire a non-blocking exclusive `flock` on `<dest>/.alder-backup.lock` in `alder-backup-fs` before creating `.incoming` or swapping `current`, held for the full backup/restore lifecycle.
- **Dedup hardening:** Extend the stored file metadata / `unchanged()` predicate in `alder-backup` (manifest v1 additive optional fields or v2 if needed; see question 2) to include `ctime` and `inode` alongside `(size, mtime, mode)`—or verify content hash on ambiguous matches—so same-size, same-mtime edits are never silently skipped.

### 3. Verification layout & CI (`proofs/`, `models/`, `tools/xtask/src/claims.rs`)

- **Kani harnesses:** Add `#[cfg(kani)]` harnesses in `alder-fileops` (`details`, `archive::confine`, `staged`, `trash`) and `alder-update-kernel` / `alder-fileops-kernel`, run in a dedicated non-blocking-until-green CI lane.
- **TLA+ specs:** Add `models/` containing TLC specs + calibrated negative configurations for: (1) `backup-exchange.tla`, (2) `fileops-save-stage.tla`, (3) `update-rollback.tla`.
- **Lean 4 / Aeneas:** Refactor `alder-fileops-kernel/src/plan.rs` off `BTreeMap`/`BTreeSet` onto `Vec`/slices (matching `alder-kernel` and `alder-update-kernel`), then bring up the Charon/Aeneas/Lean 4 toolchain (#78) targeting `alder-update-kernel` first, followed by `groves-kernel` and `alder-fileops-kernel`.
- **Audit `docs/verification.md` & `cargo xtask claims`:** Correct `P1`–`P8`, `E1`/`E3`/`E4`, and `N1`–`N7` from `Proved` to their actual current status (`Property-tested` / `Planned`) and teach `cargo xtask claims` to reject `Proved` or `Modelled` unless the referenced file exists under `proofs/` or `models/`.

## Compatibility and reversibility

- **Files & Editor:** No public port or on-disk format changes; switching local `GioFs::rename` to `rustix` is strictly safer and drop-in compatible.
- **Backup manifests:** Adding optional fields (e.g. `ctime`, `inode`) to `backup.json` stays backward-compatible with v1 backups (older manifests simply fall back to copying rather than hard-linking on the first run after upgrade, or compare content). Locking `<dest>/.alder-backup.lock` is ignored by older versions and does not affect the `Home` symlink or `current/` layout.
- **Reversibility:** Every piece (Kani harnesses, TLA+ models, `rustix` local ops, `ignore` walker, `flock`) is isolated and independently reversible.

## Alternatives

| Option | Verdict |
| --- | --- |
| **Replace `alder-fileops` with `cosmic-files` or direct GIO calls** | Rejected. `cosmic-files` couples operations to `iced`/`libcosmic` and still uses GVFS for network/mounts; raw GIO lacks Alder's non-blocking conflict state machine, capability permits, `fsync`, `StageId` sweeping, and Grove Trash scanning. |
| **Prove every kernel crate in Lean 4 (including taskbar & notifications)** | Rejected. High proof-engineering cost for low-consequence UI state machines where `proptest` + mutants already give strong assurance. |
| **Property testing only (no TLA+, Kani, or Lean 4)** | Rejected for data-safety and boot-safety cores. Property tests over in-memory fakes cannot exhaustively explore crash/power-loss interleavings (TLA+) or all 4,096 bit-level mode combinations (Kani). |
| **Targeted formal verification on core data/boot crates + pragmatic Ring 2 reuse (this RFC)** | **Proposed.** Puts formal rigor where data loss or unbootable machines are at stake, and borrows proven crates/syscalls everywhere else. |

## Evidence and rollout

Checked (read in tree on 2026-12-27):
- `crates/alder-fileops-kernel/` (2,632 LOC), `crates/alder-fileops/` (15,962 LOC), `crates/alder-fileops-gio/` (5,183 LOC).
- `crates/alder-backup/` (5,033 LOC), `crates/alder-backup-fs/` (1,235 LOC), `crates/alder-backupd/` (1,906 LOC).
- `crates/kernel/{alder-kernel,alder-update-kernel,groves-kernel}/` (2,994 LOC total).
- `docs/verification.md` and `docs/rfcs/2026-12-12-alder-files.md`.
- Not yet run: Kani harnesses, TLC model checker, or Charon/Aeneas translation on this workspace.

Rollout steps (independently shippable):
1. Correct claim statuses in `docs/verification.md` and add the `proofs/` / `models/` existence check to `cargo xtask claims` (FH4).
2. Switch local `GioFs::rename` (`NoReplace`) to `rustix::fs::renameat_with(RenameFlags::NOREPLACE)` (FH1), and add `alder-backup` destination `flock` (FH3) + `unchanged()` dedup fix (FH2).
3. Add Kani harnesses for `details`, `archive::confine`, `staged`, and `trash` + CI lane.
4. Add TLA+ specs under `models/` for `alder-backup` `RENAME_EXCHANGE`, `alder-fileops::save` + `staged`, and `alder-update-kernel` + `bootc` reboot/rollback.
5. Add Loom tests for `alder-backupd/src/engine.rs` coordination.
6. Refactor `alder-fileops-kernel/src/plan.rs` off `BTreeMap`/`BTreeSet` and stand up Lean 4 / Aeneas proofs starting with `alder-update-kernel` (#78, #187).
7. Evaluate swapping `search_walk.rs` internals to `ignore` while keeping `End::accounts_for` tests green.

## Unresolved questions

1. **Owner:** Confirm narrowing Lean 4 / Aeneas proof scope strictly to `alder-update-kernel`, `groves-kernel`, and `alder-fileops-kernel` (leaving `alder-kernel` taskbar and `alder-notifyd` on `proptest` + mutants).
2. **Owner:** For `alder-backup` hard-link deduplication (FH2), is comparing `(size, mtime, ctime, inode, mode)` sufficient (zero extra disk reads, catches `utimensat`/mtime-preserving edits because `ctime` still advances), or should backups also store a fast content hash (e.g. BLAKE3) to detect silent corruption / bit-rot?
3. Should `alder-fileops-kernel` move under `crates/kernel/alder-fileops-kernel` as part of the upcoming monorepo topology cleanup so all Ring 0 proof targets live in one directory?

## Decision log

2026-12-27: Owner clarified that formal verification (Lean 4 / TLA+ / Loom) is intended for data-safety core crates rather than UI, and approved pragmatic reuse of existing Linux/Rust building blocks where Alder's UX guarantees stay intact. Drafted for owner review and acceptance.
