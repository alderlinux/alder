# Formal models (`models/`)

This directory holds TLA+ specifications and TLC configurations for Alder's high-stakes crash-consistency and reboot-safety protocols (RFC #1516). Each specification ships with:

- a **positive `.cfg`** representing the shipped protocol (must pass TLC with zero invariant violations), and
- a **calibrated negative `-negative.cfg`** that introduces a concrete bug (omitted sync, missing namespace/boot guard, or unverified/unconfirmed staging) and **must fail TLC** with a counterexample.

## Specifications

| Model | Protocol & Claims | Positive Config | Calibrated Negative Control |
| --- | --- | --- | --- |
| `backup-exchange.tla` | `alder-backup` + `alder-backupd` (`FsStore`) `RENAME_EXCHANGE` crash-consistency (`HB3`) | `backup-exchange.cfg` (`AllowUnsyncedCommit = FALSE`) | `backup-exchange-negative.cfg` (`AllowUnsyncedCommit = TRUE`: omits pre-commit `syncfs`, corrupting `current` on power loss) |
| `fileops-save-stage.tla` | `alder-fileops::save` + `staged.rs` (`StageId::judge`) atomic save & dead-writer sweep under PID reuse and namespaces (`F9`, `F19`) | `fileops-save-stage.cfg` (`CheckBootAndNs = TRUE`) | `fileops-save-stage-negative.cfg` (`CheckBootAndNs = FALSE`: sweeper in another PID namespace deletes a live writer's staged file) |
| `fileops-rename-many.tla` | `alder-fileops::journal::rename_many` cycle-breaking under `RenameMode::NoReplace`, mid-batch failure, and reverse-order Undo (`F8`) | `fileops-rename-many.cfg` (`RecordTempInJournal = TRUE`) | `fileops-rename-many-negative.cfg` (`RecordTempInJournal = FALSE`: omits the temporary cycle-break rename from the undo journal, stranding the entry on Undo and violating `UndoRestoresInitial`) |
| `update-rollback.tla` | `alder-update-kernel` + `bootc` verify-before-stage, known-good retention, and sticky rollback (`U1`, `U2`, `U4`) | `update-rollback.cfg` (`AllowUnverifiedStage = FALSE`, `AllowDropKnownGood = FALSE`) | `update-rollback-negative.cfg` (`AllowUnverifiedStage = TRUE`, `AllowDropKnownGood = TRUE`: violates `U1_VerifyBeforeStage` and `U2_KnownGoodRetained`) |

## Running TLC

With `tla2tools.jar` installed (e.g. from the TLA+ releases):

```sh
# Positive checks (each must report "Model checking completed. No error has been found.")
java -XX:+UseParallelGC -cp tla2tools.jar tlc2.TLC -config models/backup-exchange.cfg models/backup-exchange.tla
java -XX:+UseParallelGC -cp tla2tools.jar tlc2.TLC -config models/fileops-save-stage.cfg models/fileops-save-stage.tla
java -XX:+UseParallelGC -cp tla2tools.jar tlc2.TLC -config models/fileops-rename-many.cfg models/fileops-rename-many.tla
java -XX:+UseParallelGC -cp tla2tools.jar tlc2.TLC -config models/update-rollback.cfg models/update-rollback.tla

# Negative controls (each MUST fail with an invariant violation counterexample)
! java -XX:+UseParallelGC -cp tla2tools.jar tlc2.TLC -config models/backup-exchange-negative.cfg models/backup-exchange.tla
! java -XX:+UseParallelGC -cp tla2tools.jar tlc2.TLC -config models/fileops-save-stage-negative.cfg models/fileops-save-stage.tla
! java -XX:+UseParallelGC -cp tla2tools.jar tlc2.TLC -config models/fileops-rename-many-negative.cfg models/fileops-rename-many.tla
! java -XX:+UseParallelGC -cp tla2tools.jar tlc2.TLC -config models/update-rollback-negative.cfg models/update-rollback.tla
```

Note: TLA+ module names use underscores (`backup_exchange`, `fileops_save_stage`, `fileops_rename_many`, `update_rollback`) because hyphens are subtraction in TLA+; TLC accepts the file path directly or via `-deadlock` if needed.

## Alloy models (`relational/`)

Two small Alloy 6 models, written from the [world charter](../docs/world-charter.md) for the places where outside actors and the order of events matter. They share nothing, so they are two files. Each header says what its steps were checked against, what it assumes and what it leaves out.

| Model | World | Objectives |
| --- | --- | --- |
| `UpdateLife.als` | An image is offered, fetched, checked, staged, started, judged, kept or left, while the registry moves the tag, the power fails and root acts by hand | O1, and O3 for updates |
| `SessionLock.als` | A request to lock, the locked session, and what opens it, while a passer-by and another program of the same user act | O2, and O3 for the lock |

The models are written by hand from the code and the documents. Nothing ties them to the code, and nothing was run on a machine: a check that passes is evidence about the model at its scope, not about Alder. Three kinds of command say what does not hold:

- `KnownFailure_*` checks fail, and have to: in `UpdateLife.als` until the issue each names is settled, in `SessionLock.als` because an assert needs the rule that is left out.
- `Limit_*` runs show what the design does not prevent.
- `Attack_*` runs show an attack being tried and stopped.

```sh
ALLOY_BIN=alloy python3 models/relational/calibrate.py --skip-referee   # the commands and the planted faults
ALLOY_BIN=alloy python3 models/relational/calibrate.py                  # also tauten's alloy-referee; hours
```

Neither CI nor `cargo xtask gate` runs them. They need Alloy 6.2; on a shared machine, set `ALLOY_BIN` to tauten's `tools/alloy-referee/alloy-capped`. `mutants.json` holds the planted faults, `referee-allow.json` the referee's findings that are accepted, each with its reason.

**State, 1 January 2027: work in progress, on hold.** Every command and planted fault gave the expected result. The referee has run to the end on `SessionLock.als` only, so the checks of `UpdateLife.als` are not calibrated.

The model these replace, `AlderDesktop.als`, described the desk of the withdrawn plan of 31 December 2026 and is in the history only.
