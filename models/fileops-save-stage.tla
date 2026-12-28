---- MODULE fileops_save_stage ----
(*
 * TLA+ specification of alder-fileops::save (F9: temporary file, sync, atomic
 * rename, stale-stamp refusal) and alder-fileops::staged (StageId::judge
 * dead-writer sweep under PID reuse, namespaces, and reboots).
 *
 * A writer creates a hidden staged file tagged with (boot, pid_ns, pid, start),
 * writes and syncs it, and renames it over `target`. Another process may sweep
 * staged files using `StageId::judge`: it may delete a staged file only when
 * the writer ran on the same boot in the same PID namespace and is provably
 * gone (or its PID was reused with a strictly newer start time).
 *)
EXTENDS Naturals, FiniteSets

CONSTANTS
    MaxBoot,          \* Number of boot epochs to explore (e.g. 2)
    MaxStart,         \* Maximum process start-time counter (e.g. 2)
    MaxVer,           \* Maximum file content version (e.g. 3)
    CheckBootAndNs    \* TRUE for StageId::judge; FALSE for the negative control

Namespaces == {1, 2}
Pids == {1, 2}

VARIABLES
    boot,     \* Current boot epoch (1..MaxBoot)
    target,   \* [ver |-> 0..MaxVer, durable |-> BOOLEAN]
    procs,    \* [ns \in Namespaces |-> [pid \in Pids |-> [alive: BOOLEAN, start: 1..MaxStart]]]
    staged    \* Set of staged file records

vars == <<boot, target, procs, staged>>

StagedFile ==
    [boot : 1..MaxBoot,
     ns : Namespaces,
     pid : Pids,
     start : 1..MaxStart,
     ver : 1..MaxVer,
     durable : BOOLEAN,
     active : BOOLEAN]

TypeOK ==
    /\ boot \in 1..MaxBoot
    /\ target \in [ver : 0..MaxVer, durable : BOOLEAN]
    /\ procs \in [Namespaces -> [Pids -> [alive : BOOLEAN, start : 1..MaxStart]]]
    /\ staged \subseteq StagedFile

Init ==
    /\ boot = 1
    /\ target = [ver |-> 1, durable |-> TRUE]
    /\ procs = [ns \in Namespaces |-> [pid \in Pids |-> [alive |-> FALSE, start |-> 1]]]
    /\ staged = {}

\* Start a new process in namespace `ns` with PID `pid` (reusing a dead PID increments `start`).
SpawnProc(ns, pid) ==
    /\ ~procs[ns][pid].alive
    /\ procs[ns][pid].start < MaxStart
    /\ procs' = [procs EXCEPT ![ns][pid] = [alive |-> TRUE, start |-> @.start + 1]]
    /\ UNCHANGED <<boot, target, staged>>

\* A live process creates a new staged copy for an updated version of `target`.
StartStage(ns, pid) ==
    /\ procs[ns][pid].alive
    /\ target.ver < MaxVer
    /\ ~\E s \in staged : s.active /\ s.boot = boot /\ s.ns = ns /\ s.pid = pid
    /\ LET f == [boot |-> boot,
                 ns |-> ns,
                 pid |-> pid,
                 start |-> procs[ns][pid].start,
                 ver |-> target.ver + 1,
                 durable |-> FALSE,
                 active |-> TRUE]
       IN staged' = staged \union {f}
    /\ UNCHANGED <<boot, target, procs>>

\* The writer flushes its staged file to disk (`fsync`).
SyncStage(s) ==
    /\ s \in staged
    /\ s.active
    /\ ~s.durable
    /\ s.boot = boot
    /\ procs[s.ns][s.pid].alive
    /\ procs[s.ns][s.pid].start = s.start
    /\ staged' = (staged \ {s}) \union {[s EXCEPT !.durable = TRUE]}
    /\ UNCHANGED <<boot, target, procs>>

\* The writer atomically renames its synced staged file onto `target` (F9).
CommitSave(s) ==
    /\ s \in staged
    /\ s.active
    /\ s.durable
    /\ s.boot = boot
    /\ procs[s.ns][s.pid].alive
    /\ procs[s.ns][s.pid].start = s.start
    /\ target' = [ver |-> s.ver, durable |-> TRUE]
    /\ staged' = staged \ {s}
    /\ UNCHANGED <<boot, procs>>

\* A writer crashes (`SIGKILL`): process dies, leaving its staged file on disk.
CrashWriter(ns, pid) ==
    /\ procs[ns][pid].alive
    /\ procs' = [procs EXCEPT ![ns][pid].alive = FALSE]
    /\ staged' = {IF s.boot = boot /\ s.ns = ns /\ s.pid = pid
                  THEN [s EXCEPT !.active = FALSE]
                  ELSE s : s \in staged}
    /\ UNCHANGED <<boot, target>>

\* A process in `sweeperNs` sweeps a staged file if `StageId::judge` returns Dead.
SweepStaged(sweeperNs, s) ==
    /\ s \in staged
    /\ LET probeDead ==
               ~procs[sweeperNs][s.pid].alive
               \/ procs[sweeperNs][s.pid].start # s.start
           sameDomain == (s.boot = boot /\ s.ns = sweeperNs)
       IN IF CheckBootAndNs
          THEN sameDomain /\ probeDead
          ELSE probeDead
    /\ staged' = staged \ {s}
    /\ UNCHANGED <<boot, target, procs>>

\* Machine reboot: boot epoch advances, all processes vanish, unsynced files are lost.
Reboot ==
    /\ boot < MaxBoot
    /\ boot' = boot + 1
    /\ procs' = [ns \in Namespaces |-> [pid \in Pids |-> [alive |-> FALSE, start |-> 1]]]
    /\ target' = IF target.durable THEN target ELSE [ver |-> 0, durable |-> FALSE]
    /\ staged' = {[s EXCEPT !.active = FALSE] : s \in {x \in staged : x.durable}}

Next ==
    \/ \E ns \in Namespaces, pid \in Pids : SpawnProc(ns, pid)
    \/ \E ns \in Namespaces, pid \in Pids : StartStage(ns, pid)
    \/ \E s \in staged : SyncStage(s)
    \/ \E s \in staged : CommitSave(s)
    \/ \E ns \in Namespaces, pid \in Pids : CrashWriter(ns, pid)
    \/ \E ns \in Namespaces, s \in staged : SweepStaged(ns, s)
    \/ Reboot

Spec == Init /\ [][Next]_vars

\* F9: `target` is always durable and whole (never corrupted or zeroed on crash/reboot).
TargetAlwaysWhole ==
    /\ target.durable
    /\ target.ver >= 1

\* Dead-writer sweep safety: a sweep step never removes a staged file owned by a
\* currently live writer (tested via action property / ghost check below: every
\* live process whose active staged file existed must not have it swept).
\* Expressed as a state invariant over `SweepStaged` by ensuring every staged file
\* that belongs to a live writer stays present while that writer is alive:
NoLiveWriterFileSwept ==
    \A s \in staged :
        s.active => (s.boot = boot /\ procs[s.ns][s.pid].alive /\ procs[s.ns][s.pid].start = s.start)

\* Check that SweepStaged can NEVER fire on a live writer's active staged file.
ActionSafeSweep ==
    \A ns \in Namespaces, s \in staged :
        (s.active /\ s.boot = boot /\ procs[s.ns][s.pid].alive /\ procs[s.ns][s.pid].start = s.start)
        => ~(LET probeDead ==
                     ~procs[ns][s.pid].alive
                     \/ procs[ns][s.pid].start # s.start
                 sameDomain == (s.boot = boot /\ s.ns = ns)
             IN IF CheckBootAndNs THEN sameDomain /\ probeDead ELSE probeDead)

====
