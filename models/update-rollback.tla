---- MODULE update_rollback ----
(*
 * TLA+ specification of alder-update-kernel + bootc reboot and rollback
 * safety (U1: verify_before_stage, U2: known_good_retained,
 * U4: rollback_not_reoffered).
 *
 * Models OS image verification, staging, rebooting into a staged image,
 * boot-health confirmation vs automatic rollback, sticky rollback refusal,
 * explicit user re-request, and arbitrary power loss.
 *)
EXTENDS FiniteSets

CONSTANTS
    Images,               \* Finite set of image digests, e.g. {"A", "B", "C"}
    InitialBooted,        \* Initially booted known-good image, e.g. "A"
    AllowUnverifiedStage, \* FALSE normally; TRUE for negative control (breaks U1)
    AllowDropKnownGood    \* FALSE normally; TRUE for negative control (breaks U2)

None == "None"
OptImages == Images \union {None}

VARIABLES
    booted,        \* Currently running deployment (in Images)
    staged,        \* Next deployment queued for reboot (in OptImages)
    stagedByUser,  \* TRUE iff `staged` was explicitly requested by the user
    rollback,      \* Previous deployment kept as fallback (in OptImages)
    verified,      \* Subset of Images whose signature was verified
    knownGood,     \* Subset of Images confirmed to boot cleanly
    rolledBack,    \* Subset of Images rolled back from (sticky until user requests)
    userRequested  \* Image explicitly requested by the user (in OptImages)

vars == <<booted, staged, stagedByUser, rollback, verified, knownGood, rolledBack, userRequested>>

TypeOK ==
    /\ booted \in Images
    /\ staged \in OptImages
    /\ stagedByUser \in BOOLEAN
    /\ rollback \in OptImages
    /\ verified \subseteq Images
    /\ knownGood \subseteq Images
    /\ rolledBack \subseteq Images
    /\ userRequested \in OptImages

Init ==
    /\ booted = InitialBooted
    /\ staged = None
    /\ stagedByUser = FALSE
    /\ rollback = None
    /\ verified = {InitialBooted}
    /\ knownGood = {InitialBooted}
    /\ rolledBack = {}
    /\ userRequested = None

\* Signature verification succeeds for `img`.
Verify(img) ==
    /\ img \in Images
    /\ img \notin verified
    /\ verified' = verified \union {img}
    /\ UNCHANGED <<booted, staged, stagedByUser, rollback, knownGood, rolledBack, userRequested>>

\* User explicitly requests `img` (overrides sticky rollback refusal for `img`).
UserRequest(img) ==
    /\ img \in Images
    /\ img # booted
    /\ userRequested' = img
    /\ UNCHANGED <<booted, staged, stagedByUser, rollback, verified, knownGood, rolledBack>>

\* Stage `img` for the next boot.
Stage(img) ==
    /\ img \in Images
    /\ img # booted
    /\ staged = None
    /\ (AllowUnverifiedStage \/ img \in verified)
    /\ (img \notin rolledBack \/ userRequested = img)
    \* Never overwrite rollback with an unconfirmed booted image unless negative control is active.
    /\ (AllowDropKnownGood \/ booted \in knownGood)
    /\ staged' = img
    /\ stagedByUser' = (userRequested = img)
    /\ userRequested' = IF userRequested = img THEN None ELSE userRequested
    /\ UNCHANGED <<booted, rollback, verified, knownGood, rolledBack>>

\* Reboot into the staged deployment: previous `booted` becomes `rollback`.
Reboot ==
    /\ staged # None
    /\ booted' = staged
    /\ rollback' = booted
    /\ staged' = None
    /\ stagedByUser' = FALSE
    /\ UNCHANGED <<verified, knownGood, rolledBack, userRequested>>

\* Boot health check passes on the currently running deployment.
ConfirmBootHealth ==
    /\ booted \notin knownGood
    /\ knownGood' = knownGood \union {booted}
    /\ UNCHANGED <<booted, staged, stagedByUser, rollback, verified, rolledBack, userRequested>>

\* Boot health fails (or user rolls back) -> return to `rollback`, mark bad `booted` sticky.
Rollback ==
    /\ rollback # None
    /\ booted' = rollback
    /\ rollback' = None
    /\ staged' = None
    /\ stagedByUser' = FALSE
    /\ rolledBack' = rolledBack \union {booted}
    /\ userRequested' = IF userRequested = booted THEN None ELSE userRequested
    /\ UNCHANGED <<verified, knownGood>>

\* Power loss during download/verification leaves deployments and rollback intact (U3).
PowerLoss ==
    /\ UNCHANGED vars

Next ==
    \/ \E img \in Images : Verify(img)
    \/ \E img \in Images : UserRequest(img)
    \/ \E img \in Images : Stage(img)
    \/ Reboot
    \/ ConfirmBootHealth
    \/ Rollback
    \/ PowerLoss

Spec == Init /\ [][Next]_vars

\* U1: Never stage an unverified image.
U1_VerifyBeforeStage ==
    staged # None => staged \in verified

\* U2: Every reachable state retains at least one known-good deployment in booted or rollback.
U2_KnownGoodRetained ==
    (booted \in knownGood) \/ (rollback # None /\ rollback \in knownGood)

\* U4: A rolled-back image is not staged unless explicitly requested by the user.
U4_RollbackNotReoffered ==
    staged # None => (staged \notin rolledBack \/ stagedByUser)

====
