# Formal TLA+ Models (`models/`)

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

## `relational/`: withdrawn

`relational/AlderDesktop.als` and its `calibrate.py` are an Alloy model of a desk that Alder is not building: the plan of 31 December 2026, withdrawn by the [settled direction](../docs/rfcs/2027-01-01-settled-direction.md). Its checks are not evidence about Alder. The model that replaces it is [#1578](https://github.com/alderlinux/alder/issues/1578).
