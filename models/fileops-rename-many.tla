---- MODULE fileops_rename_many ----
(*
 * TLA+ specification of alder-fileops::journal::rename_many (#824, #1535):
 * batch rename with chain ordering, temporary-name cycle breaking under
 * RenameMode::NoReplace, mid-batch failure, and atomic reverse-order Undo.
 *
 * Models a mixed batch containing a 3-cycle (1 -> 2 -> 3 -> 1) and a chain
 * (4 -> 5). Every rename requires the destination slot to be empty
 * (NoReplace). When only cycles remain, one entry steps into a fresh
 * temporary slot so the cycle opens into a chain. A mid-batch I/O failure may
 * halt execution after any rename; Undo then replays the recorded steps in
 * reverse order.
 *)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS
    RecordTempInJournal \* TRUE for shipped rename_many; FALSE for negative control

Empty == 0
Entries == {1, 2, 3, 4}
BaseSlots == {1, 2, 3, 4, 5}
TempSlots == {6}
Slots == BaseSlots \union TempSlots

TargetOf ==
    [e \in Entries |->
        CASE e = 1 -> 2
          [] e = 2 -> 3
          [] e = 3 -> 1
          [] e = 4 -> 5]

InitialFs ==
    [s \in Slots |-> IF s \in Entries THEN s ELSE Empty]

Phases == {"Run", "Failed", "Done", "Undoing", "Undone"}

PendingRec ==
    [id : Entries, at : Slots, to : BaseSlots]

JournalStep ==
    [now : Slots, back : Slots]

VARIABLES
    phase,   \* Current batch/undo lifecycle phase
    fs,      \* Slot -> Entry or Empty
    pending, \* Pending rename items (with current location `at` and target `to`)
    journal  \* Recorded undo steps, newest first (matching `did.reverse()`)

vars == <<phase, fs, pending, journal>>

TypeOK ==
    /\ phase \in Phases
    /\ fs \in [Slots -> Entries \union {Empty}]
    /\ pending \subseteq PendingRec
    /\ journal \in Seq(JournalStep)

Init ==
    /\ phase = "Run"
    /\ fs = InitialFs
    /\ pending = {[id |-> e, at |-> e, to |-> TargetOf[e]] : e \in Entries}
    /\ journal = <<>>

\* A pending item whose final destination is free moves directly into place.
StepFinal(p) ==
    /\ phase = "Run"
    /\ p \in pending
    /\ fs[p.to] = Empty
    /\ fs[p.at] = p.id
    /\ fs' = [fs EXCEPT ![p.at] = Empty, ![p.to] = p.id]
    /\ pending' = pending \ {p}
    /\ journal' = <<[now |-> p.to, back |-> p.at]>> \o journal
    /\ UNCHANGED phase

\* With only cycles remaining, move one entry at its original slot into a free
\* temporary slot to open the cycle.
StepBreakCycle(p, t) ==
    /\ phase = "Run"
    /\ \A q \in pending : fs[q.to] # Empty
    /\ p \in pending
    /\ p.at = p.id
    /\ t \in TempSlots
    /\ fs[t] = Empty
    /\ fs[p.at] = p.id
    /\ fs' = [fs EXCEPT ![p.at] = Empty, ![t] = p.id]
    /\ pending' = (pending \ {p}) \union {[p EXCEPT !.at = t]}
    /\ journal' = IF RecordTempInJournal
                  THEN <<[now |-> t, back |-> p.at]>> \o journal
                  ELSE journal
    /\ UNCHANGED phase

\* An I/O error interrupts the batch before all items finish; recorded steps
\* remain in the journal for Undo.
FailMidBatch ==
    /\ phase = "Run"
    /\ pending # {}
    /\ phase' = "Failed"
    /\ UNCHANGED <<fs, pending, journal>>

\* All items reached their final targets.
FinishBatch ==
    /\ phase = "Run"
    /\ pending = {}
    /\ phase' = "Done"
    /\ UNCHANGED <<fs, pending, journal>>

\* Begin undoing either a completed batch or a partially failed batch.
StartUndo ==
    /\ phase \in {"Failed", "Done"}
    /\ phase' = "Undoing"
    /\ UNCHANGED <<fs, pending, journal>>

\* Replay one recorded undo step under RenameMode::NoReplace.
UndoStep ==
    /\ phase = "Undoing"
    /\ Len(journal) > 0
    /\ LET s == Head(journal)
       IN /\ fs[s.now] # Empty
          /\ fs[s.back] = Empty
          /\ fs' = [fs EXCEPT ![s.back] = fs[s.now], ![s.now] = Empty]
          /\ journal' = Tail(journal)
    /\ UNCHANGED <<phase, pending>>

\* All recorded undo steps have been applied.
FinishUndo ==
    /\ phase = "Undoing"
    /\ Len(journal) = 0
    /\ phase' = "Undone"
    /\ UNCHANGED <<fs, pending, journal>>

\* Terminal stuttering step so TLC does not flag completion as deadlock.
DoneStutter ==
    /\ phase = "Undone"
    /\ UNCHANGED vars

Next ==
    \/ \E p \in pending : StepFinal(p)
    \/ \E p \in pending, t \in TempSlots : StepBreakCycle(p, t)
    \/ FailMidBatch
    \/ FinishBatch
    \/ StartUndo
    \/ UndoStep
    \/ FinishUndo
    \/ DoneStutter

Spec == Init /\ [][Next]_vars

\* No entry is ever overwritten, duplicated, or lost at any step of a batch,
\* mid-batch failure, or undo.
ConservationOfEntries ==
    \A e \in Entries : Cardinality({s \in Slots : fs[s] = e}) = 1

\* When the batch completes without failure, every entry stands at its target
\* slot and no temporary slot remains occupied.
DoneMatchesTarget ==
    phase = "Done" =>
        /\ \A e \in Entries : fs[TargetOf[e]] = e
        /\ \A t \in TempSlots : fs[t] = Empty

\* Every undo step is always valid under NoReplace (source present, destination free).
UndoStepAlwaysSafe ==
    (phase = "Undoing" /\ Len(journal) > 0) =>
        /\ fs[Head(journal).now] # Empty
        /\ fs[Head(journal).back] = Empty

\* After Undo finishes (from either Done or FailMidBatch), every entry is back
\* at its original slot and no temporary file is left behind (F8).
UndoRestoresInitial ==
    phase = "Undone" => fs = InitialFs

====
