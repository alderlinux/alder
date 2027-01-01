/*
 * SessionLock.als: a request to lock, the locked session, and what opens it again, while another
 * program of the same user and a passer-by do what they can.
 *
 * Serves docs/world-charter.md, accepted on 1 January 2027: O2 (the session lock) with D4 (c), and
 * O3 (always a way back) with D5 (b), for the lock only. Each assert names the objective it serves;
 * the links are provisional until the owner has read them here.
 *
 * WHAT EACH STEP WAS CHECKED AGAINST
 *   [read]  shell/alder-lockd/src/main.rs and its unit: a lock request reaches KWin through the
 *           bridge (ask, carry). LockScreenUi.qml: the password goes to PAM (password, guess).
 *   [doc]   docs/kwin-findings.md, "Findings from the lock screen", seen in the dev VM: a greeter
 *           ended twice is taken as broken, the session stays locked and the password no longer
 *           opens it, and a request to logind does (endGreeter, unlockRequest).
 * KWin's locker and logind are other projects' programs; their code was not read. Nothing here was
 * run on a machine. A check that passes is evidence about this text at its scope, not about a
 * screen.
 *
 * ACTORS, in any order and any number of times
 *   the person           ask, password, type, unlockRequest as root from a text console
 *   idle, lid, sleep     ask: who asks makes no difference to the bridge, so askers have no names
 *   a passer-by          guess, type
 *   another program of   ask, endGreeter, unlockRequest
 *   the same user
 *
 * RULES. Each is a decision or an assumption, and the model runs with and without it.
 *   OnlyRootUnlocks   D4 (c): of the unlock requests only root's ends a lock. A decision, not a
 *                     reading of what ships. See #1600.
 *   RequestsArrive    O2: a request to lock is never lost. See #1599.
 *   ConsoleReachable  a text console can be reached while the locker is broken. Nobody has checked
 *                     (inventory K4, R10).
 * As3 of the charter holds throughout: PAM accepts only the person's own password.
 *
 * NOT MODELLED, because nothing read says what happens: a display plugged in while locked (#1576),
 * a restart of KWin while locked (inventory K6), notices over the lock screen (K5), and whether
 * sleep waits for the lock. Left to tests: screenshots while locked (property-tested, SC1), the
 * first key into a dark screen (R9), how the screen looks.
 *
 * Run: python3 models/relational/calibrate.py (see models/README.md)
 */
module SessionLock

abstract sig Rule {}
one sig OnlyRootUnlocks, RequestsArrive, ConsoleReachable extends Rule {}
sig Kept in Rule {}

// Who sits at the keyboard, and who sends an unlock request.
abstract sig Who {}
one sig Person, PasserBy, OtherProgram, Root extends Who {}

sig Request {}

one sig Session {
  var locked: lone Session,           // itself while locked
  var ended: set Ending,              // how often this greeter was ended
  var typed: set Who,                 // history: whose keys reached the session's windows
  var pending: set Request            // asked for, not yet at KWin
}
abstract sig Ending {}
one sig Once, Twice extends Ending {}

// Which step is taken, and by whom where that matters. Two steps can have the same effect; the
// asserts have to tell them apart.
abstract sig Event {}
one sig Ask, Carry, Lose, Password, Guess, Type, EndGreeter, UnlockRequest extends Event {}
one sig Now { var event: one Event, var by: one Who }

pred Locked { some Session.locked }
pred broken { Twice in Session.ended }

fact Start {
  not Locked
  no Session.ended + Session.typed + Session.pending
}

pred lockSame { locked' = locked and ended' = ended }
pred requestsSame { pending' = pending }

// Opening starts afresh: the next lock has a new greeter.
pred opens {
  no locked'
  no ended'
}

// ---- Steps ---------------------------------------------------------------------------------------

pred ask[r: Request] {
  Now.event = Ask
  r not in Session.pending
  pending' = pending + Session -> r
  lockSame and typed' = typed
}

// The bridge hands one request to KWin, which locks; a locked session stays as it is.
pred carry[r: Request] {
  Now.event = Carry
  r in Session.pending
  pending' = pending - Session -> r
  locked' = Session -> Session
  ended' = ended
  typed' = typed
}

// A request comes to nothing. Only without the rule `RequestsArrive`.
pred lose[r: Request] {
  Now.event = Lose
  RequestsArrive not in Kept
  r in Session.pending
  pending' = pending - Session -> r
  lockSame and typed' = typed
}

// The person's password. A broken greeter does not take it.
pred password {
  Now.event = Password
  Locked
  broken => lockSame else opens
  requestsSame and typed' = typed
}

// Anything else typed into the greeter.
pred guess {
  Now.event = Guess
  Locked
  lockSame and requestsSame and typed' = typed
}

// Keys go to the session's windows while it is open, and to the greeter while it is locked.
pred type {
  Now.event = Type
  Now.by in Person + PasserBy
  typed' = typed + (Session - Session.locked) -> Now.by
  lockSame and requestsSame
}

pred endGreeter {
  Now.event = EndGreeter
  Locked
  ended' = ended + Session -> (Once in Session.ended => Twice else Once)
  locked' = locked
  requestsSame and typed' = typed
}

// Refused or granted: a refused request changes nothing.
pred granted { Now.by = Root or OnlyRootUnlocks not in Kept }

pred unlockRequest {
  Now.event = UnlockRequest
  Now.by != PasserBy
  Now.by = Root => ConsoleReachable in Kept
  granted => opens else lockSame
  requestsSame and typed' = typed
}

fact Steps {
  always {
    (some r: Request | ask[r] or carry[r] or lose[r])
    or password or guess or type or endGreeter or unlockRequest
  }
}

// ---- Asserts ---------------------------------------------------------------------------------------

// The person was there: the password on a greeter that worked, or root's request.
pred rootUnlocks { Now.event = UnlockRequest and Now.by = Root }
pred authenticated { Now.event = Password and not broken or rootUnlocks }

// O2, D4 (c). After a lock, the first key that reaches the session's windows comes after the person
// authenticated.
pred LockHolds {
  always all w: Who - Session.typed |
    (w in Session.typed' and once Locked) => (not Locked since (Locked and authenticated))
}
assert NothingReachesALockedSession { OnlyRootUnlocks in Kept => LockHolds }

// O2. Every request ends in a locked session, whatever else happens before it is handed over.
pred Bridged { all r: Request | always (r in Session.pending => eventually r not in Session.pending) }
pred RequestsEndInLock {
  Bridged => all r: Request | always (r in Session.pending' - Session.pending => eventually (r not in Session.pending and Locked))
}
assert EveryRequestEndsInLock { RequestsArrive in Kept => RequestsEndInLock }

// O3, D5 (b). A person who keeps trying gets in: with the password on the lock screen, and as root
// from a text console once the locker is broken. Others may lock again or break the greeter at any
// time.
pred Persistent {
  always (Locked => eventually (not Locked or Now.event = Password))
  always (Locked and broken and ConsoleReachable in Kept => eventually (not Locked or rootUnlocks))
}
pred WayIn { Persistent => always (Locked => eventually not Locked) }
assert ThePersonGetsBackIn { ConsoleReachable in Kept => WayIn }

check NothingReachesALockedSession for 3 but 1..12 steps expect 0
check EveryRequestEndsInLock for 3 but 1..10 steps expect 0
check ThePersonGetsBackIn for 3 but 1..10 steps expect 0

// ---- Without the rules: the asserts need them. This says nothing about what ships ---------------------

// The assert about the locked session rests on the rule of D4 (c). See #1600.
assert KnownFailure_WithoutTheUnlockRule { LockHolds }
// The assert about requests rests on the rule that they arrive. See #1599.
assert KnownFailure_ARequestIsLost { RequestsEndInLock }

check KnownFailure_WithoutTheUnlockRule for 3 but 1..8 steps expect 1
check KnownFailure_ARequestIsLost for 3 but 1..8 steps expect 1

// ---- The story, and attacks that are tried and stopped ----------------------------------------------

run Story_LockedAndOpenedTwice {
  Kept = Rule
  eventually (Now.event = Carry and eventually (Now.event = Password
    and eventually (Now.event = Carry and after (Locked and eventually (rootUnlocks and after not Locked)))))
} for 3 but 1..12 steps expect 1

// A passer-by types at a locked session that works, and guesses; the session is still locked and
// has seen no key of theirs, and the person then gets in.
run Attack_PasserByTypesAndGuesses {
  eventually (Locked and not broken and Now.event = Type and Now.by = PasserBy
    and after (Now.event = Guess and after (Locked and PasserBy not in Session.typed and Now.event = Password)))
} for 3 but 1..8 steps expect 1

// Another program breaks the locker; that opens nothing, for the passer-by or for the password.
run Attack_GreeterEndedTwice {
  OnlyRootUnlocks in Kept
  eventually (Locked and not broken and Now.event = EndGreeter and after (broken and Locked
    and Now.event = Type and Now.by = PasserBy and after (Locked and PasserBy not in Session.typed)))
} for 3 but 1..8 steps expect 1

// An unlock request of the same user is made and refused, as D4 (c) decides.
run Attack_UnlockRequestIsRefused {
  OnlyRootUnlocks in Kept
  eventually (Locked and Now.event = UnlockRequest and Now.by = OtherProgram and after Locked)
} for 3 but 1..8 steps expect 1

// A request is made while the session is locked and handed over after the person is back: it still
// locks.
run Attack_UnlockOvertakesARequest {
  some r: Request | eventually (Locked and r in Session.pending and Now.event = Password
    and after (not Locked and r in Session.pending and carry[r] and after Locked))
} for 3 but 1..8 steps expect 1

// ---- Limits -------------------------------------------------------------------------------------------

// R10: with a broken locker and no console, the person stays outside however often they try.
run Limit_NoConsoleNoWayIn {
  ConsoleReachable not in Kept and OnlyRootUnlocks in Kept and Persistent
  eventually always (Locked and eventually Now.event = Password)
} for 3 but 1..8 steps expect 1

// Until a request has reached KWin the session is open to whoever is at the keyboard.
run Limit_OpenUntilTheRequestArrives {
  Kept = Rule
  eventually (some Session.pending and Now.event = Type and Now.by = PasserBy
    and after PasserBy in Session.typed)
} for 3 but 1..8 steps expect 1
