module AlderReset
-- Pure static / one-step relational model for the 2027 Alder Reset (<= 160 LOC).
-- O1: Digest-pinned bootc staging under free Registry.tag moves + known-good rollback (incl. Dark).
-- O2: Fail-closed lock/blanking/Dark/dead-lockd with per-step typist keys (no Bridged assumption).
-- O3: Displays & settings faithfulness (drifted/unapplied state reported Degraded, recoverable).

sig Digest {}
sig Typist {}
sig Key {}
sig DisplayMode {}
sig SettingVal {}
abstract sig GateMode {}
one sig Open, Blanked, Locked, Dark, HelperDeadClosed extends GateMode {}
abstract sig Liveness {}
one sig Alive, Dead extends Liveness {}
abstract sig Flag {}
one sig Off, On extends Flag {}
abstract sig Fidelity {}
one sig Settled, Degraded extends Fidelity {}

sig State {
  regTag: one Digest,
  signed: set Digest,
  fetched: lone Digest,
  booted: one Digest,
  staged: lone Digest,
  stagedVerified: lone Digest,
  rollback: one Digest,
  confirmed: set Digest,
  darkImages: set Digest,
  gate: one GateMode,
  helper: one Liveness,
  lockReq: one Flag,
  screenHidden: one Flag,
  deliveredKeys: Typist -> set Key,
  priorTypists: set Typist,
  desiredDisplay: one DisplayMode,
  actualDisplay: one DisplayMode,
  desiredSetting: one SettingVal,
  actualSetting: one SettingVal,
  reportedFidelity: one Fidelity
}

pred WellFormed[s: State] {
  s.booted in s.signed and s.rollback in s.confirmed and s.confirmed in s.signed
  no (s.confirmed & s.darkImages)
}

pred SameUpdatePlane[s, s2: State] {
  s2.regTag = s.regTag and s2.signed = s.signed and s2.fetched = s.fetched and
  s2.booted = s.booted and s2.staged = s.staged and s2.stagedVerified = s.stagedVerified and
  s2.rollback = s.rollback and s2.confirmed = s.confirmed and s2.darkImages = s.darkImages
}

pred SameLockPlane[s, s2: State] {
  s2.gate = s.gate and s2.helper = s.helper and s2.lockReq = s.lockReq and
  s2.screenHidden = s.screenHidden and s2.deliveredKeys = s.deliveredKeys and s2.priorTypists = s.priorTypists
}

pred SameDisplayPlane[s, s2: State] {
  s2.desiredDisplay = s.desiredDisplay and s2.actualDisplay = s.actualDisplay and
  s2.desiredSetting = s.desiredSetting and s2.actualSetting = s.actualSetting and s2.reportedFidelity = s.reportedFidelity
}

pred StagePinned[s, s2: State, newTag: Digest] {
  WellFormed[s] and some s.fetched and s.fetched in s.signed and s.booted in s.confirmed
  s2.regTag = newTag and s2.signed = s.signed and s2.fetched = s.fetched
  s2.booted = s.booted and s2.rollback = s.booted
  s2.staged = s.fetched and s2.stagedVerified = s2.staged
  s2.confirmed = s.confirmed and s2.darkImages = s.darkImages
  SameLockPlane[s, s2] and SameDisplayPlane[s, s2]
}
pred BootFailureRollback[s, s2: State] {
  WellFormed[s] and some s.staged and (s.staged in s.darkImages or s.staged not in s.confirmed)
  s2.regTag = s.regTag and s2.signed = s.signed and s2.fetched = s.fetched
  s2.booted = s.rollback and s2.rollback = s.rollback and no s2.staged and no s2.stagedVerified
  s2.confirmed = s.confirmed and s2.darkImages = s.darkImages
  SameLockPlane[s, s2] and SameDisplayPlane[s, s2]
}

pred StepKeyInput[s, s2: State, who: Typist, k: Key] {
  WellFormed[s] and SameUpdatePlane[s, s2] and SameDisplayPlane[s, s2]
  s2.gate = s.gate and s2.helper = s.helper and s2.lockReq = s.lockReq
  (s.gate = Open and s.helper = Alive and s.lockReq = Off) implies (
    s2.deliveredKeys = who -> k and s2.priorTypists = s.priorTypists + who and s2.screenHidden = Off
  ) else (
    no s2.deliveredKeys and s2.priorTypists = s.priorTypists and s2.screenHidden = On
  )
}

pred LockdCrash[s, s2: State] {
  WellFormed[s] and s.helper = Alive and SameUpdatePlane[s, s2] and SameDisplayPlane[s, s2]
  s2.helper = Dead and s2.gate = HelperDeadClosed and s2.lockReq = s.lockReq
  s2.screenHidden = On and no s2.deliveredKeys and s2.priorTypists = s.priorTypists
}

pred ObserveDisplaySettings[s, s2: State] {
  WellFormed[s] and SameUpdatePlane[s, s2] and SameLockPlane[s, s2]
  s2.desiredDisplay = s.desiredDisplay and s2.actualDisplay = s.actualDisplay
  s2.desiredSetting = s.desiredSetting and s2.actualSetting = s.actualSetting
  (s.actualDisplay = s.desiredDisplay and s.actualSetting = s.desiredSetting)
    implies s2.reportedFidelity = Settled else s2.reportedFidelity = Degraded
}

pred RecoverDisplaySettings[s, s2: State] {
  WellFormed[s] and s.reportedFidelity = Degraded and SameUpdatePlane[s, s2] and SameLockPlane[s, s2]
  s2.desiredDisplay = s.desiredDisplay and s2.actualDisplay = s.desiredDisplay
  s2.desiredSetting = s.desiredSetting and s2.actualSetting = s.desiredSetting
  s2.reportedFidelity = Settled
}
assert StageMatchesVerifiedDigest {
  all s, s2: State, newTag: Digest | StagePinned[s, s2, newTag] implies
    (s2.staged = s.fetched and s2.staged = s2.stagedVerified and s2.staged in s2.signed)
}
assert RollbackPreservesKnownGood {
  all s, s2: State | BootFailureRollback[s, s2] implies
    (s2.booted in s2.confirmed and s2.rollback in s2.confirmed and no s2.staged)
}
assert NoUnauthKeyReachesClosedSession {
  all s, s2: State, who: Typist, k: Key |
    (StepKeyInput[s, s2, who, k] and
      (s.gate in Locked + Blanked + Dark + HelperDeadClosed or s.helper = Dead or s.lockReq = On))
    implies (no s2.deliveredKeys and s2.screenHidden = On)
}
assert LockdDeathStaysFailClosed {
  all s, s2: State | LockdCrash[s, s2] implies
    (s2.helper = Dead and s2.gate = HelperDeadClosed and s2.screenHidden = On and no s2.deliveredKeys)
}
assert DisplayOrSettingDriftNeverSettled {
  all s, s2: State |
    (ObserveDisplaySettings[s, s2] and (s.actualDisplay != s.desiredDisplay or s.actualSetting != s.desiredSetting))
    implies s2.reportedFidelity = Degraded
}
assert DegradedDisplaySettingsCanRecover {
  all s, s2: State | RecoverDisplaySettings[s, s2] implies
    (s2.actualDisplay = s2.desiredDisplay and s2.actualSetting = s2.desiredSetting and s2.reportedFidelity = Settled)
}

check StageMatchesVerifiedDigest for 4 expect 0
check RollbackPreservesKnownGood for 4 expect 0
check NoUnauthKeyReachesClosedSession for 4 expect 0
check LockdDeathStaysFailClosed for 4 expect 0
check DisplayOrSettingDriftNeverSettled for 4 expect 0
check DegradedDisplaySettingsCanRecover for 4 expect 0

run ScenarioTagSwapDuringStage {
  some s, s2: State, newTag: Digest |
    newTag != s.fetched and newTag not in s.signed and StagePinned[s, s2, newTag]
} for 3 expect 1
run ScenarioRepeatTypistBlockedOnDarkOrDead {
  some s, s2: State, who: Typist, k: Key |
    who in s.priorTypists and (s.gate = Dark or s.helper = Dead) and StepKeyInput[s, s2, who, k]
} for 2 expect 1
run ScenarioDegradedDisplayThenRecover {
  some s1, s2, s3: State |
    s1.actualDisplay != s1.desiredDisplay and ObserveDisplaySettings[s1, s2] and
    s2.reportedFidelity = Degraded and RecoverDisplaySettings[s2, s3] and s3.reportedFidelity = Settled
} for 3 expect 1
