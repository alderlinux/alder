/*
 * UpdateLife.als: the life of a system update. An image is offered, fetched, checked, staged,
 * started, judged, kept or left; what is remembered of it; what the machine does next.
 *
 * Serves docs/world-charter.md, accepted on 1 January 2027: O1 (update integrity) with D2 (b) and
 * D3 (c), and O3 (always a way back) with D5 (b) and D6 (b), for updates only. Each assert names
 * the objective it serves; the links are provisional until the owner has read them here.
 *
 * WHAT EACH STEP WAS CHECKED AGAINST
 *   [read]     alder's code: look, offer, fetch, stage, giveUp, askBack, carryBack, cancel
 *              (crates/alder-update-kernel/src/lib.rs, crates/alder-update-core/src/driver.rs,
 *              services/alder-updated/src/{bootc,service}.rs, units alder-update.timer and
 *              alder-updated.service).
 *   [kernel]   the decision is in the kernel and read there, but nothing in the image sends the
 *              event (#1584, #1369): bootReport, and what signInGood and signInBad do to the
 *              record. They happen only `some HealthReports`. Without it the model is the machine
 *              as it ships.
 *   [bootc]    `bootc status` and `bootc rollback`, read in bootc 1.17.1 (status.rs, deploy.rs); the
 *              status parser names that version. `queued` is bootc's own reading: the entry that
 *              starts by default is not the one that runs. restart, powerLoss and menu follow
 *              image/vm/drill.sh and the fake in alder-update-core, not a reading of ostree.
 * Nothing here was run on a machine, and the model is not derived from the code. A check that
 * passes is evidence about this text at its scope, not about the service.
 *
 * ACTORS, in any order and any number of times
 *   the registry       moveTag: the tag names any image, signed or not, new or seen before
 *   any program        look: reading the status is not gated, and a reading writes the record
 *   power              powerLoss between any two steps; giveUp for a failed or interrupted command
 *   the person         askBack, cancel, restart, menu, and signing in
 *   the person as root handUpgrade, handRollback, also while the service is at work
 *
 * ASSUMPTIONS
 *   As1, As2, As4 of the charter: bootc does what its commands say, the signature check is sound,
 *     and a saved record is still there. `OnlyCheckedImagesRun` rests on As1. See also #1598.
 *   InstalledWorks: the image put there by the installer reaches the desk. The service takes the
 *     first image it sees as confirmed.
 *   Settles and Lived (below), for the two asserts that say something happens in the end.
 *
 * NOT MODELLED: download conditions, notices, polkit's answer, the channel choices (#1589), asking
 * for a rejected image (the kernel has the event, nothing sends it: #1588), an origin that does not
 * enforce the policy (#1154), a damaged or unreadable record (R8), the retired staging script
 * (#1596), and the bootloader's own counting of starts, which D3 (c) asks for and no code or
 * accepted text describes (`Limit_NoGreeterIsNeverCounted`). Package contents, looks and speed are for a
 * test on a running image.
 *
 * TWO SHORTCUTS. The kernel's `OnTrial(d, n)` and `Confirmed(d)` are `seen = d` with d outside or
 * inside `confirmed`: its code keeps the two in step. Calls to the service are served one at a
 * time, so only the registry, root and power step in while `phase` is not Idle.
 *
 * Run: python3 models/relational/calibrate.py (see models/README.md)
 */
module UpdateLife

// ---- Images ------------------------------------------------------------------------------------

sig Image {}
one sig Installed in Image {}
sig Signed in Image {}        // the release key signed it
sig Broken in Image {}        // it never reaches the desk
sig Dark in Broken {}         // it does not even reach the greeter, so nobody can sign in

// ---- State -------------------------------------------------------------------------------------

one sig Registry { var tag: one Image }

// The entries on disk, as bootc keeps them. `first` is the one that starts by default.
one sig Machine {
  var booted, first: one Image,
  var staged, rollback: lone Image
}

abstract sig Strikes {}
one sig Zero, One, Two extends Strikes {}

// What outlives a restart.
one sig Record {
  var rejected, confirmed: set Image,
  var seen: lone Image,
  var strikes: one Strikes
}

abstract sig Phase {}
one sig Idle, Offered, Checked, GoingBack extends Phase {}

// What does not.
one sig Service {
  var phase: one Phase,
  var target: lone Image
}

// What really happened: the images that reached the desk. No step reads it.
one sig Truth { var reached: set Image }

// Something tells the service how starts and sign-ins went. Nothing does today.
lone sig HealthReports {}

// Which step is taken. Two steps can have the same effect; the asserts have to tell them apart.
abstract sig Event {}
one sig MoveTag, Look, Offer, Fetch, Stage, GiveUp, AskBack, CarryBack, Cancel, BootReport, SignInGood,
  SignInBad, Restart, PowerLoss, Menu, HandUpgrade, HandRollback extends Event {}
one sig Now { var event: one Event }

pred queued { Machine.first != Machine.booted }

fact Start {
  Machine.booted = Installed
  Machine.first = Installed
  no Machine.staged + Machine.rollback
  no Record.rejected + Record.confirmed + Record.seen
  Record.strikes = Zero
  quiet
  Truth.reached = Installed
}

// ---- What stays as it is ------------------------------------------------------------------------

pred quiet { Service.phase = Idle and no Service.target }
pred slotsSame {
  booted' = booted and first' = first and staged' = staged and rollback' = rollback
}
pred recordSame {
  rejected' = rejected and confirmed' = confirmed and seen' = seen and strikes' = strikes
}
pred serviceSame { phase' = phase and target' = target }
pred serviceRests { after quiet }

// ---- The service ---------------------------------------------------------------------------------

// Every reading of the status updates the record. `left` is the image a step gives up besides.
pred observed[left: set Image] {
  confirmed' = confirmed + Record -> (no Record.seen => Machine.booted else none)
  seen' = Record -> Machine.booted
  strikes' = Record -> (Record.seen = Machine.booted => Record.strikes else Zero)
  rejected' = rejected + Record -> (left + (queued => Machine.booted else none))
}

// May the service put `i` in place of what runs? Read after the record was updated.
pred welcome[i: Image] {
  not queued
  Machine.booted in Record.confirmed'
  i not in Machine.booted + Machine.rollback
  i not in Record.rejected
}

// Any program asks for the status; also a check that finds nothing to offer.
pred look {
  Now.event = Look
  Service.phase = Idle
  observed[none]
  slotsSame and serviceSame
}

// The timer, or "Check now", finds an image to offer.
pred offer {
  Now.event = Offer
  Service.phase = Idle
  observed[none]
  welcome[Registry.tag]
  Registry.tag != Machine.staged
  phase' = Service -> Offered
  target' = Service -> Registry.tag
  slotsSame
}

// The download brings what the tag names now, and passes only if that is the image that was offered
// and the release key signed it. Both are checked on what arrived, so one step stands for the
// download and the check. bootc has one staged slot, and the download takes it.
pred fetch {
  Now.event = Fetch
  Service.phase = Offered
  Registry.tag = Service.target
  Registry.tag in Signed
  phase' = Service -> Checked
  target' = target
  no staged'
  booted' = booted and first' = first and rollback' = rollback
  recordSame
}

// The status is read again first: root may have acted since.
pred stage {
  Now.event = Stage
  Service.phase = Checked
  observed[none]
  welcome[Service.target]
  staged' = Machine -> Service.target
  booted' = booted and first' = first and rollback' = rollback
  serviceRests
}

// Refused, failed, interrupted, or the service was stopped. A download that was refused has still
// taken the staged slot.
pred giveUp {
  Now.event = GiveUp
  Service.phase != Idle
  serviceRests
  staged' = staged or (Service.phase = Offered and no staged')
  booted' = booted and first' = first and rollback' = rollback
  recordSame
}

// The service had a reason to give up.
pred refused {
  Service.phase = Offered and (Registry.tag != Service.target or Registry.tag not in Signed)
  or Service.phase = Checked and (queued or Machine.booted not in Record.confirmed
    or Service.target in Machine.booted + Machine.rollback + Record.rejected)
}

// ---- Going back ------------------------------------------------------------------------------------

// `bootc rollback`. A second one takes the first back. A staged image is dropped.
pred swapped {
  some Machine.rollback
  first' = Machine -> (queued => Machine.booted else Machine.rollback)
  no staged'
  booted' = booted and rollback' = rollback
}

// "Roll back". The record is saved before the command runs.
pred askBack {
  Now.event = AskBack
  Service.phase = Idle
  some Machine.rollback
  not queued
  observed[Machine.booted]
  phase' = Service -> GoingBack
  target' = target
  slotsSame
}

pred carryBack {
  Now.event = CarryBack
  Service.phase = GoingBack
  swapped
  serviceRests
  recordSame
}

pred cancel {
  Now.event = Cancel
  Service.phase = Idle
  queued
  observed[none]
  swapped
  serviceSame
}

// ---- Judging an image ------------------------------------------------------------------------------

// The machine leaves an image that failed two sign-ins and was never confirmed.
pred leavesIfFailed {
  (Record.strikes' = Two and Machine.booted not in Record.confirmed' and some Machine.rollback and not queued)
    => phase' = Service -> GoingBack and target' = target
    else serviceSame
}
fun failed: set Image {
  { i: Machine.booted | Record.strikes' = Two and i not in Record.confirmed' and some Machine.rollback }
}

// Early in every start, before the greeter.
pred bootReport {
  Now.event = BootReport
  some HealthReports
  Service.phase = Idle
  observed[failed]
  leavesIfFailed
  slotsSame
}

// A sign-in reached the desk and stayed there.
pred signInGood {
  Now.event = SignInGood
  Machine.booted not in Broken
  Service.phase = Idle
  reached' = reached + Truth -> Machine.booted
  some HealthReports => {
    confirmed' = confirmed + Record -> Machine.booted
    seen' = Record -> Machine.booted
    rejected' = rejected and strikes' = strikes
  } else recordSame
  slotsSame and serviceSame
}

// A sign-in ended without a desk: the image's fault, or the person's own file.
pred signInBad {
  Now.event = SignInBad
  Machine.booted not in Dark
  Service.phase = Idle
  (some HealthReports and Record.seen = Machine.booted and Machine.booted not in Record.confirmed) => {
    strikes' = Record -> (Record.strikes = Zero => One else Two)
    confirmed' = confirmed and seen' = seen
    rejected' = rejected + Record -> failed
    leavesIfFailed
  } else (recordSame and serviceSame)
  slotsSame
}

// ---- Starts ------------------------------------------------------------------------------------------

// The entries without a staged image: the first one starts.
pred startsFirst {
  booted' = first
  rollback' = Machine -> (Machine.booted + Machine.rollback - Machine.first)
  first' = first
}

pred restart {
  Now.event = Restart
  some Machine.staged => {
    booted' = staged and first' = staged and rollback' = booted
  } else startsFirst
  no staged'
  serviceRests and recordSame
}

// A staged image is put in place by an orderly shutdown only.
pred powerLoss {
  Now.event = PowerLoss
  startsFirst
  no staged'
  serviceRests and recordSame
}

// The second line of the boot menu, for one start.
pred menu {
  Now.event = Menu
  some Machine.staged => {
    booted' = booted and first' = staged and rollback' = staged
  } else {
    some Machine.rollback
    booted' = Machine -> (Machine.booted + Machine.rollback - Machine.first)
    rollback' = first
    first' = first
  }
  no staged'
  serviceRests and recordSame
}

// ---- Root, and the registry ----------------------------------------------------------------------------

// `bootc upgrade` asks nobody but the signature policy.
pred handUpgrade {
  Now.event = HandUpgrade
  Registry.tag in Signed - Machine.booted
  staged' = Machine -> Registry.tag
  first' = booted
  booted' = booted and rollback' = rollback
  recordSame and serviceSame
}

pred handRollback {
  Now.event = HandRollback
  swapped
  recordSame and serviceSame
}

pred moveTag { Now.event = MoveTag and slotsSame and recordSame and serviceSame }

fact Steps {
  always (moveTag or look or offer or fetch or stage or giveUp
    or askBack or carryBack or cancel or bootReport or signInGood or signInBad
    or restart or powerLoss or menu or handUpgrade or handRollback)
  always (tag' = tag or Now.event = MoveTag)
  always (reached' = reached or Now.event = SignInGood)
}

// ---- Words for the asserts -----------------------------------------------------------------------------

pred InstalledWorks { Installed not in Broken }
pred did[e: set Event] { Now.event in e }
pred stepsIn { Now.event in AskBack + Cancel + Menu + HandUpgrade + HandRollback }

// From some time on the tag stays, nobody steps in, and no command fails without a reason.
pred Settles {
  eventually always {
    tag' = tag
    not stepsIn and not did[PowerLoss]
    did[GiveUp] => refused
    Service.phase != Idle => eventually Service.phase = Idle
    did[Restart] => Service.phase = Idle
  }
}

// An ordinary life: the machine is restarted again and again, and in each start somebody signs in
// if that can be done, and the timer then comes round. With health reports, each start is reported
// before anyone signs in, and a queued way back is taken at once.
pred Lived {
  always eventually did[Restart]
  always (did[Restart] => after {
    (not did[Restart]) until (did[SignInGood + SignInBad] or queued or Machine.booted in Dark)
    some HealthReports => (not did[Restart + SignInGood + SignInBad]) until did[BootReport]
  })
  always (did[SignInGood + SignInBad] =>
    after ((not did[Restart]) until (did[Offer] or queued or (did[Look] and not welcome[Registry.tag]) or Registry.tag = Machine.staged)))
}

// ---- Asserts -------------------------------------------------------------------------------------------

// O1, D2 (b). Whatever the registry does, an image that runs was checked by the service when it was
// what the registry gave, unless root staged it; and it was signed in both cases.
assert OnlyCheckedImagesRun {
  always all i: Machine.booted - Installed | i in Signed and {
    once (did[HandUpgrade] and Registry.tag = i)
    or once (Registry.tag = i and Service.target = i and after Service.phase = Checked)
  }
}

// O1. An image the service went back from waits for the next start only when root staged it again.
assert AnImageLeftIsNotStagedAgain {
  always all i: Machine.staged |
    once (Machine.booted = i and Service.phase = GoingBack)
      => (i in Machine.staged since (did[HandUpgrade] and Registry.tag = i))
}

// O3. One of the two systems on disk has reached the desk, as long as root stages nothing.
assert AWorkingImageIsKept {
  (InstalledWorks and always not did[HandUpgrade])
    => always some (Machine.booted + Machine.rollback) & Truth.reached
}

// O1, D3. Left alone, the machine leaves an image that reached the desk only for one it staged. The
// exception is a success that comes after the way back was queued: see `Limit_ASuccessTooLate`.
assert AnImageThatWorkedIsNotLeft {
  (some HealthReports and InstalledWorks and always not stepsIn)
    => always all i: Machine.booted |
      (once (Machine.booted = i and i in Truth.reached and not queued) and Machine.booted' != i)
        => Machine.booted' = Machine.staged
}

// O1, D3 (sign-ins), and O3. A machine on an image without a desk gets back to one with a desk.
pred BrokenGivesWay {
  (InstalledWorks and Settles and Lived and always not did[HandUpgrade])
    => always (Machine.booted in Broken - Dark => eventually Machine.booted in Truth.reached)
}
assert ABrokenImageGivesWay { some HealthReports => BrokenGivesWay }

// O3, D6 (b). Whatever happened before, the image the tag settles on gets to the disk.
pred NewImageArrives {
  (InstalledWorks and no Dark and Settles and Lived and always not did[HandUpgrade])
    => all c: Signed | (eventually always Registry.tag = c)
      => eventually c in Machine.(booted + staged + rollback)
}
assert UpdatesGoOn { some HealthReports => NewImageArrives }

// O3. What is never offered again was left by someone's choice: the service was told to go back from
// it, or root rolled back from it. Holds without the boot menu only; see the known failures.
pred RejectedWereLeft {
  always all i: Record.rejected |
    once (Machine.booted = i and (Service.phase = GoingBack or did[HandRollback] and not queued))
}
assert RejectedImagesWereLeft { (always not did[Menu]) => RejectedWereLeft }

// Three images: the installed one and two updates. A life that repeats itself after n steps also does
// after n + 1, so one length covers the shorter ones and is faster than `1..n`. Each length is at
// least that of the shortest life that shows the planted faults of mutants.json. Run once at more on
// 1 January 2027, with the same results: the first four and the last with four images and 12 or 14
// steps, ABrokenImageGivesWay with 16 steps, UpdatesGoOn with 18.
check OnlyCheckedImagesRun for 3 but 8..8 steps expect 0
check AnImageLeftIsNotStagedAgain for 3 but 13..13 steps expect 0
check AWorkingImageIsKept for 3 but 11..11 steps expect 0
check AnImageThatWorkedIsNotLeft for 3 but 11..11 steps expect 0
check ABrokenImageGivesWay for 3 but 11..11 steps expect 0
check UpdatesGoOn for 3 but 11..11 steps expect 0
check RejectedImagesWereLeft for 3 but 8..8 steps expect 0

// ---- Known failures: these do not hold, and the run shows why ---------------------------------------------

// #1584: as shipped, nothing confirms a new image, and nothing leaves a broken one (#1369).
assert KnownFailure_UpdatesStopAfterOne { no HealthReports => NewImageArrives }
assert KnownFailure_ABrokenImageStays { no HealthReports => BrokenGivesWay }
// Not filed: a start from the boot menu reads as a queued rollback, so the image the person went
// back to is the one that is rejected.
assert KnownFailure_TheMenuRejectsTheWrongImage { RejectedWereLeft }

check KnownFailure_UpdatesStopAfterOne for 3 but 1..16 steps expect 1
check KnownFailure_ABrokenImageStays for 3 but 1..16 steps expect 1
check KnownFailure_TheMenuRejectsTheWrongImage for 3 but 1..10 steps expect 1

// ---- The story: every step has its turn -----------------------------------------------------------------

// A update to B, B fails two sign-ins, the machine is back on A, C arrives and runs.
run Story_BackAndOnwards {
  some HealthReports and InstalledWorks
  always not (stepsIn or did[PowerLoss])
  some disj b, c: Image - Installed {
    b in Broken - Dark
    eventually (Machine.booted = b and eventually (Machine.booted = Installed and eventually (Machine.booted = c and did[SignInGood])))
  }
} for 3 but 1..20 steps expect 1

run Story_AskedAndCancelled {
  eventually (did[AskBack] and eventually (did[CarryBack] and eventually (did[Cancel] and eventually did[Restart])))
} for 3 but 1..12 steps expect 1

// The premises of the two asserts about the end are met by a life in which the machine itself goes
// back from a broken update.
run Story_PremisesAreMet {
  some HealthReports and InstalledWorks and no Dark and Settles and Lived
  always not (stepsIn or did[PowerLoss])
  eventually (Machine.booted in Broken and did[CarryBack])
} for 3 but 1..16 steps expect 1

// ---- Attacks: tried, and stopped by the guard each is named for ------------------------------------------

// The tag moves between the offer and the download; both images are signed.
run Attack_TagMovesBeforeTheDownload {
  eventually (Service.phase = Offered and Registry.tag + Service.target in Signed
    and Registry.tag != Service.target and did[GiveUp])
} for 3 but 1..8 steps expect 1

run Attack_UnsignedImageIsOffered {
  eventually (Service.phase = Offered and Registry.tag = Service.target
    and Registry.tag not in Signed and did[GiveUp])
} for 3 but 1..8 steps expect 1

// A rejected image is offered again when nothing else stands in the way.
run Attack_RejectedImageIsOfferedAgain {
  always not did[HandUpgrade]
  eventually (did[Look] and not queued and Machine.booted in Record.confirmed' and no Machine.staged
    and Registry.tag in Signed & Record.rejected - Machine.booted - Machine.rollback)
} for 4 but 1..18 steps expect 1

// A newer image is offered while the running one is on trial.
run Attack_NewImageDuringATrial {
  eventually (did[Look] and not queued and some Record.seen and Machine.booted not in Record.confirmed'
    and Registry.tag in Signed - Record.rejected - Machine.booted - Machine.rollback)
} for 3 but 1..10 steps expect 1

// Root queues a rollback while the service holds a checked image.
run Attack_RollbackWhileStaging {
  eventually (Service.phase = Checked and not queued and did[HandRollback]
    and after (queued and Service.phase = Checked and did[GiveUp]))
} for 4 but 1..14 steps expect 1

// The power goes after the way back was recorded and before it was commanded.
run Attack_PowerLossBeforeGoingBack {
  some HealthReports
  eventually (Service.phase = GoingBack and Record.strikes = Two and did[PowerLoss]
    and after eventually (did[BootReport] and after eventually did[CarryBack]))
} for 3 but 1..14 steps expect 1

// ---- Limits: what the design does not prevent -------------------------------------------------------------

// #1588: a rollback asked for and cancelled leaves the running image rejected.
run Limit_CancelLeavesTheImageRejected {
  always not did[Menu]
  some i: Image | eventually (i not in Record.rejected and Machine.booted = i and did[AskBack]
    and after (did[CarryBack] and after (did[Cancel] and after (not queued and Machine.booted = i and i in Record.rejected))))
} for 3 but 1..12 steps expect 1

// #1588: the tag stays on a rejected image, and the machine never takes it although it works.
run Limit_ARejectedImageIsNeverTaken {
  some HealthReports and InstalledWorks and no Broken and Settles and Lived and always not did[HandUpgrade]
  eventually always (Registry.tag in Signed & Record.rejected and Machine.booted != Registry.tag
    and no Machine.staged)
} for 3 but 1..18 steps expect 1

// A rollback by hand that nobody reads before the restart is not remembered: once a newer image has
// pushed the one left out of the rollback slot, it is offered again.
run Limit_AnUnseenRollbackIsForgotten {
  always not did[HandUpgrade + Menu + AskBack]
  some i: Image | eventually (Machine.booted = i and did[HandRollback]
    and after eventually (did[Stage] and Service.target = i))
} for 4 but 1..20 steps expect 1

// As shipped, the way out of a stopped machine is `bootc upgrade` by hand, and it costs the last
// image that is known to work.
run Limit_UpgradeByHandLosesTheWayBack {
  no HealthReports and InstalledWorks
  eventually (did[HandUpgrade] and Machine.booted not in Truth.reached
    and after eventually no (Machine.booted + Machine.rollback) & Truth.reached)
} for 3 but 1..12 steps expect 1

// D3 (c), second half: a start that does not reach the greeter is counted by nobody.
run Limit_NoGreeterIsNeverCounted {
  some HealthReports and InstalledWorks and Settles and Lived and always not did[HandUpgrade]
  eventually always Machine.booted in Dark
} for 3 but 1..14 steps expect 1

// The person's own broken file costs a working update.
run Limit_AWorkingImageIsLeft {
  some HealthReports and no Broken and always not stepsIn
  eventually (Service.phase = GoingBack and Registry.tag = Machine.booted)
} for 3 but 1..12 steps expect 1

// D3: after the second failed sign-in the way back is queued at once. A third sign-in that reaches
// the desk confirms the image, and the next start leaves it all the same.
run Limit_ASuccessTooLate {
  some HealthReports and InstalledWorks and always not stepsIn
  some i: Image | eventually (did[SignInGood] and Machine.booted = i
    and after (i in Record.confirmed and eventually (did[Restart] and Machine.booted = i
      and no Machine.staged and after (Machine.booted != i and i in Record.rejected))))
} for 3 but 1..12 steps expect 1
