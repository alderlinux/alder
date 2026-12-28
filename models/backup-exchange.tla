---- MODULE backup_exchange ----
(*
 * TLA+ specification of alder-backup + alder-backupd (FsStore) crash-consistency
 * using RENAME_EXCHANGE (HB3: last_good_survives).
 *
 * A backup run builds `.incoming/` (`Home/` + `backup.json`), flushes it with
 * `syncfs(2)`, atomically exchanges `.incoming/` with `current/` via
 * `renameat2(..., RENAME_EXCHANGE)`, and removes the replaced tree now sitting
 * in `.incoming/`. Power loss (`Crash`) may occur at any step and destroys any
 * unsynced tree; `current/` must always hold a complete, self-consistent backup.
 *)
EXTENDS Naturals

CONSTANTS
    MaxGen,              \* Maximum backup generation to explore (e.g. 3)
    AllowUnsyncedCommit  \* FALSE for the real protocol; TRUE for the negative control

VARIABLES
    pc,        \* Control state of the backup writer
    gen,       \* Generation counter of the most recently started run
    current,   \* Record [tree |-> Nat, manifest |-> Nat, synced |-> BOOLEAN]
    incoming   \* "Absent" or record [tree |-> Nat, manifest |-> Nat, synced |-> BOOLEAN]

vars == <<pc, gen, current, incoming>>

TreeRecord == [tree : 0..MaxGen, manifest : 0..MaxGen, synced : BOOLEAN]

TypeOK ==
    /\ pc \in {"Idle", "Prepared", "Copied", "ManifestWritten", "Synced", "Exchanged"}
    /\ gen \in 1..MaxGen
    /\ current \in TreeRecord
    /\ (incoming = "Absent" \/ incoming \in TreeRecord)

Init ==
    /\ pc = "Idle"
    /\ gen = 1
    \* Start with one complete, durable initial backup (generation 1).
    /\ current = [tree |-> 1, manifest |-> 1, synced |-> TRUE]
    /\ incoming = "Absent"

Prepare ==
    /\ pc = "Idle"
    /\ gen < MaxGen
    /\ pc' = "Prepared"
    /\ gen' = gen + 1
    /\ incoming' = [tree |-> 0, manifest |-> 0, synced |-> FALSE]
    /\ UNCHANGED current

CopyFiles ==
    /\ pc = "Prepared"
    /\ incoming # "Absent"
    /\ pc' = "Copied"
    /\ incoming' = [incoming EXCEPT !.tree = gen, !.synced = FALSE]
    /\ UNCHANGED <<gen, current>>

WriteManifest ==
    /\ pc = "Copied"
    /\ incoming # "Absent"
    /\ pc' = "ManifestWritten"
    /\ incoming' = [incoming EXCEPT !.manifest = gen, !.synced = FALSE]
    /\ UNCHANGED <<gen, current>>

SyncTree ==
    /\ pc = "ManifestWritten"
    /\ incoming # "Absent"
    /\ pc' = "Synced"
    /\ incoming' = [incoming EXCEPT !.synced = TRUE]
    /\ UNCHANGED <<gen, current>>

CommitExchange ==
    /\ incoming # "Absent"
    /\ IF AllowUnsyncedCommit
       THEN pc \in {"ManifestWritten", "Synced"}
       ELSE pc = "Synced"
    /\ pc' = "Exchanged"
    \* Atomic RENAME_EXCHANGE swaps `.incoming` and `current` in a single step.
    /\ current' = incoming
    /\ incoming' = current
    /\ UNCHANGED gen

RemoveOld ==
    /\ pc = "Exchanged"
    /\ pc' = "Idle"
    /\ incoming' = "Absent"
    /\ UNCHANGED <<gen, current>>

Discard ==
    /\ pc \in {"Prepared", "Copied", "ManifestWritten", "Synced"}
    /\ pc' = "Idle"
    /\ incoming' = "Absent"
    /\ UNCHANGED <<gen, current>>

\* Power loss at any moment: writer restarts in Idle, and any unsynced tree loses
\* its uncommitted data (modelled as tree = 0, manifest = 0).
Crash ==
    /\ pc' = "Idle"
    /\ current' =
        IF current.synced
        THEN current
        ELSE [tree |-> 0, manifest |-> 0, synced |-> FALSE]
    /\ incoming' =
        IF incoming = "Absent" THEN "Absent"
        ELSE IF incoming.synced THEN incoming
        ELSE [tree |-> 0, manifest |-> 0, synced |-> FALSE]
    /\ UNCHANGED gen

Next ==
    \/ Prepare
    \/ CopyFiles
    \/ WriteManifest
    \/ SyncTree
    \/ CommitExchange
    \/ RemoveOld
    \/ Discard
    \/ Crash

Spec == Init /\ [][Next]_vars

\* HB3: `current` always holds a whole, durable backup whose manifest matches its tree.
LastGoodSurvives ==
    /\ current.synced
    /\ current.tree >= 1
    /\ current.tree = current.manifest

====
