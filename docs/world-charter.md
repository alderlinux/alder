# World charter: Alder

```
Status:    accepted by the owner on 1 January 2027, as proposed (section 6).
           Sections 2 and 3 are provisional on D1
Brief:     none of its own. Standing in: rfcs/2027-01-01-settled-direction.md
           (accepted) and rfcs/2026-12-22-one-machine-first.md (still a draft)
           Left open by both: numbered tasks, what would cancel the work, effort before
           looking again, a signature on the goal
Inventory: docs/world-inventory.md at 4d985af0
Code read: 4d985af0
Nothing here was run. Facts are [read] or [doc], as their inventory rows say.
```

## 1. The world

### Entities

| Entity | What it is | Inventory |
|---|---|---|
| System image | a signed image named by digest | N1 |
| Deployment slots | the booted, staged and previous images | N2 |
| Update record | images rejected, confirmed, on trial | N3, N4 |
| Signature policy | which key must have signed | N7 |
| Graphical session | KWin and Alder's shell | N10 |
| Session lock | locked or not, and the request to lock | N11, N12 |
| Display arrangement | mode, scale, position; KScreen's | N21 |
| Display trial | a change waiting for Keep; not built | N22 |
| Configuration | settings files and derived files | N23-N27 |

Others: inventory A.

### Outside actors

| Actor | What it can change without Alder | Inventory |
|---|---|---|
| The person, as root | the slots, by hand | A1 |
| Crash, power loss, slow disk | a download, a save, a start | A2 |
| Registry, network | the image behind a tag | A3 |
| Another program of the same user | lock, processes, settings | A5 |
| Idle, lid, a passer-by | lock requests, input | A6 |
| A display plugged in | arrangement, what the lock covers | A7 |
| Editor, dotfiles manager, KDE's modules | configuration | A9, A10 |

### Verbs

C changes, O observes, B both.  
Updates: check, check now, stage B (V1, V3, V4); status O, though it can write (V2); roll back, cancel, boot menu C (V5, V6, V11).  
Session: lock, unlock, sleep and restart C (V18-V20); screenshot C (V21).  
Settings: edit a file, set, night light, KDE's pages C (V32, V37, V39, V40); `alder-config` O (V33-V35).  
The rest: inventory C1, C2.

### Assumptions

As1. bootc does what its commands say.  
As2. Only Alder holds the release key; signature checking is sound.  
As3. PAM accepts only the person's own password.  
As4. The disk keeps what was synced.

## 2. Objectives

### O1. Safety: update integrity

Statement: Whatever the network, the registry or a program without root does, the update service never makes the machine start an image whose digest it did not verify, and a trial image that fails gives way to the previous one.  
Protects: "updates and a way back when one breaks" (one machine first, M1).  
Parameter: D2, D3.  
Status: proposed (in force as proposed, provisional)  
Evidence today: decision property-tested over a fake; VM example tests; none for a failed trial. Inventory G, Safety.  
Check to write: an invariant with the registry's moves between any two steps of an update (method 4; TLA+, then a test on the service).

### O2. Safety: the session lock

Statement: Whatever another program of the same user does, a locked session shows none of its content and accepts no input until the person authenticates, and a lock request is never lost.  
Protects: the lock screen, one of three conditions of the M1 gate (settled direction).  
Parameter: D4.  
Status: proposed (in force as proposed, provisional)  
Evidence today: one VM drill locks and unlocks; screenshots while locked are property-tested; none with another program acting. Inventory G, Safety.  
Check to write: a small model where the other program may step between request, lock and unlock; counterexamples replayed in a VM (method 4, interleaving).

### O3. Controllability: always a way back

Statement: From every refusing or degraded state of updates, sign-in, displays and settings, shipped steps on this one machine lead back to a working session in which the refused operation can run again.  
Protects: the goal itself, one machine installed and lived in (both documents).  
Parameter: D5, D6.  
Status: proposed (in force as proposed, provisional)  
Evidence today: VM example test for the boot menu; none for other states. Inventory G, Controllability.  
Check to write: in each listed state some step is enabled and brings the way back nearer (method 4, enabled and decreasing; Alloy, then a drill).

### 2b. Why each objective is here

Not given to the writers of the checks.

O1: an image that does not reach the desk stays until a person acts (R26). Open, #1369. Others: inventory G.  
O2: a lock request from logind once reached nobody (`kwin-findings.md:141`). Fixed by a bridge. Others: inventory G.  
O3: after an update it staged itself, the machine stops checking for updates, and no shipped step confirms the new image (R1). Not filed. Others: inventory G.

## 3. Decisions

### 3a. Asked now

| id | Question | Options | Proposed | Against the proposal | Answer |
|---|---|---|---|---|---|
| D1 (contested) | Is section 1 the world? | (a) yes. (b) name what is missing, wrong or unwanted | a | Clipboard history and window provenance are adopted but left out, as not built (N19, N15). The cut apps are left out but still in the image. | |
| D2 (contested) | O1: which image may start? | (a) any signed by the release key. (b) only the digest the service verified | b | (a) is all the image promises (`image/README.md:191`). bootc, not the service, pulls and stages, so (b) rests on As1. | |
| D3 (contested) | O1: who leaves a failed trial image? | (a) the person, from the boot menu. (b) the machine, after two sign-ins without a desk. (c) as (b), and after two starts without a greeter | c | Its RFC is an unaccepted draft (#1369). The machine restarts itself, a person's own broken file can cost an update, and boot counting is untried on Alder's layout. | |
| D4 (contested) | O2: what ends a lock besides the password on the lock screen? | (a) nothing. (b) any logind unlock request of the same user. (c) such a request from root only | c | When the locker breaks, `loginctl unlock-session` is the only known way out (R10); (c) makes it need root. Nothing read shows logind telling callers apart. | |
| D5 (contested) | O3: who recovers, with what? | (a) the person, without a terminal. (b) with a terminal or text console and their password. (c) also with a rescue medium | b | "The author lives in it" fits (a) better. Under (b) a broken locker needs a text console; nobody has checked that one can be reached (R10). | |
| D6 (contested) | O3: back to what? | (a) a working session. (b) that, and the refused operation can run again. (c) the state before the failure | b | "Can run again" needs a meaning for each operation, and none is written. Under (a) a machine stuck on trial passes, so R1 is missed. | |

### 3b. Stated defaults

| id | Choice | Default | Why this default |
|---|---|---|---|
| Q1 | O1: actors | network, registry, programs without root | root running bootc is a way out (R26) |
| Q2 | O2: the other program's moves | requests on the bus; ending its own user's processes | `SECURITY.md` counts a hostile local process |
| Q3 | O2: a lost request | one that does not end in a lock | narrowest |
| Q4 | O3: states covered | R1-R14, R24-R26 | the areas the statement names |

### 3c. Deferred

| id | Question | Decided when | Until then, checks assume |
|---|---|---|---|
| Q5 | Which refusals are permanent? | an O3 run reports a state with no way out | a rejected image only (R2) |
| Q6 | Does the display countdown outlive a restart? | a design for #1553 is put forward | the last kept arrangement returns |
| Q7 | May clipboard history outlive sign-out? | a pull request for #1557 says where it lives | not checked |

## 4. Menu entries not chosen

Ingredient present, not at this sign-off:  
Faithfulness: settings show what the system applies (X2, X3).  
Safety: data kept past sign-out (H3); Q7.  
Safety: provenance of windows (N15, X4); #183.  
Determinism: image builds (C12, X11).

## 5. Pointers

Prose and code disagree in 11 places (inventory C3): one filed, #183; ten not.  
Strong statements: 14, 2 of them without evidence (inventory I).  
Defects not filed: inventory G; two readings are held back under `SECURITY.md`. Other concerns: inventory H.  
Issue #1578 names provenance, the display revert and clipboard secrets as worth modelling. The revert falls under O3; the others keep their claims in #183 and #1557. That epic is the owner's to start.  
Earlier claims, not evidence: `models/relational/` (the withdrawn direction), inventory J.

## 6. Acceptance record

| id | Answer | The owner's words | Date | Where said |
|---|---|---|---|---|
| 3b | not struck | the quotation below | 1 January 2027 | in the working session |

Accepted by the owner on 1 January 2027, as proposed. The owner's words:

> "for the charters mark them as accepted please and if I find anything missing while going through them I'll come back here to brainstorm"

Every option marked as proposed is in force. The owner may reopen any row. A change to an accepted charter is an amendment proposed to the owner, never made by an agent.

**Contested rows, left for the owner: D1, D2, D3, D4, D5 and D6.** A general acceptance does not answer a contested row; only the owner's answer by row id does. Until then each stays open, its proposed option is in force provisionally under the general acceptance, and a check written on it is marked `provisional`. One message can answer them all.

The deferred rows (3c) stay deferred until their deciding events.

## 7. Amendment log

| # | Date | What changed | Why (evidence) | Signed |
|---|---|---|---|---|
