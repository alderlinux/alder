//! The values of the port as JSON text, which is what crosses `dev.alderlinux.Backup1`: the
//! service encodes and the client decodes with the same functions, so the two cannot drift. Every
//! decoder is total: bad text is an error, never a panic.

use alder_fileops::{Mtime, Name, Path, Size, VolumeId};
use serde_json::{Value, json};

use crate::exclude::Exclusions;
use crate::manifest::{
    ManifestError, counts, counts_json, field, list, number, object, path, rule, rule_json, text,
};
use crate::port::Change;
use crate::restore::{Answer, Choice, RestorePreview, choose};
use crate::types::{
    BackupError, BackupId, Counts, Failure, Found, GroveState, Job, Location, Outcome, Phase,
    Progress, Reason, RestoreOutcome, Settings, Status, Suitability,
};

/// Why a text was not a value of the port.
pub type WireError = ManifestError;

fn parse(text: &str) -> Result<Value, WireError> {
    serde_json::from_str(text)
        .ok()
        .ok_or(ManifestError::NotJson)
}

fn name(raw: &str, key: &'static str) -> Result<Name, WireError> {
    Name::new(raw).ok().ok_or(ManifestError::Invalid(key))
}

// ---- small enums --------------------------------------------------------------------------

fn reason_str(r: Reason) -> &'static str {
    match r {
        Reason::CannotHoldLinks => "cannot-hold-links",
        Reason::CannotHoldPermissions => "cannot-hold-permissions",
        Reason::CaseInsensitive => "case-insensitive",
        Reason::ReadOnly => "read-only",
        Reason::CannotSwapFolders => "cannot-swap-folders",
        Reason::InsideHome => "inside-home",
    }
}

fn reason_of(s: &str) -> Result<Reason, WireError> {
    Ok(match s {
        "cannot-hold-links" => Reason::CannotHoldLinks,
        "cannot-hold-permissions" => Reason::CannotHoldPermissions,
        "case-insensitive" => Reason::CaseInsensitive,
        "read-only" => Reason::ReadOnly,
        "cannot-swap-folders" => Reason::CannotSwapFolders,
        "inside-home" => Reason::InsideHome,
        _ => return Err(ManifestError::Invalid("reason")),
    })
}

fn failure_str(f: Failure) -> &'static str {
    match f {
        Failure::LocationRemoved => "location-removed",
        Failure::LocationFull => "location-full",
        Failure::HomeFull => "home-full",
        Failure::Cancelled => "cancelled",
        Failure::NotReadable => "not-readable",
        Failure::Io => "io",
    }
}

fn failure_of(s: &str) -> Result<Failure, WireError> {
    Ok(match s {
        "location-removed" => Failure::LocationRemoved,
        "location-full" => Failure::LocationFull,
        "home-full" => Failure::HomeFull,
        "cancelled" => Failure::Cancelled,
        "not-readable" => Failure::NotReadable,
        "io" => Failure::Io,
        _ => return Err(ManifestError::Invalid("failure")),
    })
}

fn job_str(j: Job) -> &'static str {
    match j {
        Job::BackingUp => "backing-up",
        Job::Restoring => "restoring",
    }
}

fn job_of(s: &str) -> Result<Job, WireError> {
    match s {
        "backing-up" => Ok(Job::BackingUp),
        "restoring" => Ok(Job::Restoring),
        _ => Err(ManifestError::Invalid("job")),
    }
}

fn phase_str(p: Phase) -> &'static str {
    match p {
        Phase::Scanning => "scanning",
        Phase::Copying => "copying",
        Phase::Finishing => "finishing",
        Phase::Restoring => "restoring",
        Phase::Rebuilding => "rebuilding",
    }
}

fn phase_of(s: &str) -> Result<Phase, WireError> {
    Ok(match s {
        "scanning" => Phase::Scanning,
        "copying" => Phase::Copying,
        "finishing" => Phase::Finishing,
        "restoring" => Phase::Restoring,
        "rebuilding" => Phase::Rebuilding,
        _ => return Err(ManifestError::Invalid("phase")),
    })
}

// ---- compound values ----------------------------------------------------------------------

fn location_json(l: &Location) -> Value {
    json!({ "volume": l.volume.get(), "folder": l.folder.to_string() })
}

fn location_of(v: &Value) -> Result<Location, WireError> {
    let o = object(v, "location")?;
    Ok(Location {
        volume: VolumeId::new(number(o, "volume")?),
        folder: path(text(o, "folder")?, "folder")?,
    })
}

pub fn location_text(l: &Location) -> String {
    location_json(l).to_string()
}

pub fn location_from(t: &str) -> Result<Location, WireError> {
    location_of(&parse(t)?)
}

pub fn settings_text(s: &Settings) -> String {
    json!({
        "location": s.location.as_ref().map(location_json),
        "when_connected": s.when_connected,
        "exclusions": s.exclusions.rules().map(rule_json).collect::<Vec<_>>(),
    })
    .to_string()
}

pub fn settings_from(t: &str) -> Result<Settings, WireError> {
    let v = parse(t)?;
    let o = object(&v, "settings")?;
    let loc = field(o, "location")?;
    let location = if loc.is_null() {
        None
    } else {
        Some(location_of(loc)?)
    };
    let when_connected = field(o, "when_connected")?
        .as_bool()
        .ok_or(ManifestError::Invalid("when_connected"))?;
    let mut rules = Vec::new();
    for r in list(o, "exclusions")? {
        rules.push(rule(r)?);
    }
    Ok(Settings {
        location,
        when_connected,
        exclusions: Exclusions::from_rules(rules),
    })
}

pub fn suitability_text(s: &Suitability) -> String {
    match s {
        Suitability::Suitable => json!({ "suitable": true }),
        Suitability::Unsuitable(r) => json!({ "suitable": false, "reason": reason_str(*r) }),
    }
    .to_string()
}

pub fn suitability_from(t: &str) -> Result<Suitability, WireError> {
    let v = parse(t)?;
    let o = object(&v, "suitability")?;
    if field(o, "suitable")?.as_bool() == Some(true) {
        Ok(Suitability::Suitable)
    } else {
        Ok(Suitability::Unsuitable(reason_of(text(o, "reason")?)?))
    }
}

fn progress_json(p: &Progress) -> Value {
    json!({
        "phase": phase_str(p.phase),
        "done": counts_json(&p.done),
        "expected": p.expected.as_ref().map(counts_json),
    })
}

fn progress_of(v: &Value) -> Result<Progress, WireError> {
    let o = object(v, "progress")?;
    let expected = field(o, "expected")?;
    Ok(Progress {
        phase: phase_of(text(o, "phase")?)?,
        done: counts(o, "done")?,
        expected: if expected.is_null() {
            None
        } else {
            Some(counts(o, "expected")?)
        },
    })
}

fn outcome_json(o: &Outcome) -> Value {
    json!({
        "copied": counts_json(&o.copied),
        "unchanged": counts_json(&o.unchanged),
        "left_out": counts_json(&o.left_out),
        "unreadable": o.unreadable.iter().map(Path::to_string).collect::<Vec<_>>(),
    })
}

fn outcome_of(v: &Value) -> Result<Outcome, WireError> {
    let o = object(v, "outcome")?;
    let mut unreadable = Vec::new();
    for p in list(o, "unreadable")? {
        unreadable.push(path(
            p.as_str().ok_or(ManifestError::Invalid("unreadable"))?,
            "unreadable",
        )?);
    }
    Ok(Outcome {
        copied: counts(o, "copied")?,
        unchanged: counts(o, "unchanged")?,
        left_out: counts(o, "left_out")?,
        unreadable,
    })
}

fn grove_state_json(s: &GroveState) -> Value {
    match s {
        GroveState::Running => json!("running"),
        GroveState::Skipped => json!("skipped"),
        GroveState::Failed(w) => json!({ "failed": w }),
    }
}

fn grove_state_of(v: &Value) -> Result<GroveState, WireError> {
    match v.as_str() {
        Some("running") => return Ok(GroveState::Running),
        Some("skipped") => return Ok(GroveState::Skipped),
        _ => {}
    }
    let words = v
        .as_object()
        .and_then(|o| o.get("failed"))
        .and_then(Value::as_str)
        .ok_or(ManifestError::Invalid("grove state"))?;
    Ok(GroveState::Failed(words.to_owned()))
}

fn restore_outcome_json(r: &RestoreOutcome) -> Value {
    json!({
        "added": counts_json(&r.added),
        "kept": counts_json(&r.kept),
        "replaced": counts_json(&r.replaced),
        "groves": r.groves.iter().map(|(n, s)| json!({ "name": n.as_str(), "state": grove_state_json(s) })).collect::<Vec<_>>(),
    })
}

fn restore_outcome_of(v: &Value) -> Result<RestoreOutcome, WireError> {
    let o = object(v, "restored")?;
    let mut groves = Vec::new();
    for g in list(o, "groves")? {
        let g = object(g, "groves")?;
        groves.push((
            name(text(g, "name")?, "name")?,
            grove_state_of(field(g, "state")?)?,
        ));
    }
    Ok(RestoreOutcome {
        added: counts(o, "added")?,
        kept: counts(o, "kept")?,
        replaced: counts(o, "replaced")?,
        groves,
    })
}

pub fn status_text(s: &Status) -> String {
    match s {
        Status::NeverBackedUp => json!({ "state": "never" }),
        Status::LocationNotConnected => json!({ "state": "not-connected" }),
        Status::Running(job, p) => {
            json!({ "state": "running", "job": job_str(*job), "progress": progress_json(p) })
        }
        Status::Done { at, outcome } => {
            json!({ "state": "done", "at": at.millis(), "outcome": outcome_json(outcome) })
        }
        Status::Restored(r) => json!({ "state": "restored", "outcome": restore_outcome_json(r) }),
        Status::Failed {
            job,
            reason,
            progress,
        } => json!({
            "state": "failed",
            "job": job_str(*job),
            "reason": failure_str(*reason),
            "progress": progress.as_ref().map(progress_json),
        }),
    }
    .to_string()
}

pub fn status_from(t: &str) -> Result<Status, WireError> {
    let v = parse(t)?;
    let o = object(&v, "status")?;
    Ok(match text(o, "state")? {
        "never" => Status::NeverBackedUp,
        "not-connected" => Status::LocationNotConnected,
        "running" => Status::Running(
            job_of(text(o, "job")?)?,
            progress_of(field(o, "progress")?)?,
        ),
        "done" => Status::Done {
            at: Mtime::new(number(o, "at")?),
            outcome: outcome_of(field(o, "outcome")?)?,
        },
        "restored" => Status::Restored(restore_outcome_of(field(o, "outcome")?)?),
        "failed" => {
            let p = field(o, "progress")?;
            Status::Failed {
                job: job_of(text(o, "job")?)?,
                reason: failure_of(text(o, "reason")?)?,
                progress: if p.is_null() {
                    None
                } else {
                    Some(progress_of(p)?)
                },
            }
        }
        _ => return Err(ManifestError::Invalid("state")),
    })
}

pub fn found_text(list_: &[Found]) -> String {
    Value::Array(
        list_
            .iter()
            .map(|f| {
                json!({
                    "id": f.id.get(),
                    "computer": f.computer.as_str(),
                    "at": f.at.millis(),
                    "size": f.size.bytes(),
                    "groves": f.groves.iter().map(Name::as_str).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
    .to_string()
}

pub fn found_from(t: &str) -> Result<Vec<Found>, WireError> {
    let v = parse(t)?;
    let items = v.as_array().ok_or(ManifestError::Invalid("found"))?;
    let mut out = Vec::new();
    for item in items {
        let o = object(item, "found")?;
        let mut groves = Vec::new();
        for g in list(o, "groves")? {
            groves.push(name(
                g.as_str().ok_or(ManifestError::Invalid("groves"))?,
                "groves",
            )?);
        }
        out.push(Found {
            id: BackupId::new(number(o, "id")?),
            computer: name(text(o, "computer")?, "computer")?,
            at: Mtime::new(number(o, "at")?),
            size: Size::new(number(o, "size")?),
            groves,
        });
    }
    Ok(out)
}

pub fn preview_text(p: &RestorePreview) -> String {
    json!({
        "new": counts_json(&p.new),
        "identical": counts_json(&p.identical),
        "differs": counts_json(&p.differs),
        "rebuilt": p.rebuilt.iter().map(Name::as_str).collect::<Vec<_>>(),
        "name_taken": p.name_taken.iter().map(Name::as_str).collect::<Vec<_>>(),
    })
    .to_string()
}

fn names(o: &serde_json::Map<String, Value>, key: &'static str) -> Result<Vec<Name>, WireError> {
    let mut out = Vec::new();
    for n in list(o, key)? {
        out.push(name(n.as_str().ok_or(ManifestError::Invalid(key))?, key)?);
    }
    Ok(out)
}

pub fn preview_from(t: &str) -> Result<RestorePreview, WireError> {
    let v = parse(t)?;
    let o = object(&v, "preview")?;
    Ok(RestorePreview {
        new: counts(o, "new")?,
        identical: counts(o, "identical")?,
        differs: counts(o, "differs")?,
        rebuilt: names(o, "rebuilt")?,
        name_taken: names(o, "name_taken")?,
    })
}

/// A choice as the empty text (none), `keep` or `use`. Decoding goes through [`choose`], the one
/// place a choice is made: the service trusts what its client's dialog said.
pub fn choice_text(c: Option<Choice>) -> &'static str {
    match c.map(Choice::answer) {
        None => "",
        Some(Answer::KeepMine) => "keep",
        Some(Answer::UseBackup) => "use",
    }
}

pub fn choice_from(t: &str) -> Result<Option<Choice>, WireError> {
    match t {
        "" => Ok(None),
        "keep" => Ok(Some(choose(Answer::KeepMine))),
        "use" => Ok(Some(choose(Answer::UseBackup))),
        _ => Err(ManifestError::Invalid("choice")),
    }
}

pub fn error_text(e: &BackupError) -> String {
    match e {
        BackupError::NoLocation => json!({ "error": "no-location" }),
        BackupError::NotConnected => json!({ "error": "not-connected" }),
        BackupError::Unsuitable(r) => json!({ "error": "unsuitable", "reason": reason_str(*r) }),
        BackupError::AlreadyRunning => json!({ "error": "already-running" }),
        BackupError::NotRunning => json!({ "error": "not-running" }),
        BackupError::NoSuchBackup(id) => json!({ "error": "no-such-backup", "id": id.get() }),
        BackupError::ChoiceRequired => json!({ "error": "choice-required" }),
        BackupError::NotReadable(p) => json!({ "error": "not-readable", "path": p.to_string() }),
        BackupError::Failed(f) => json!({ "error": "failed", "reason": failure_str(*f) }),
        BackupError::SettingsManaged => json!({ "error": "settings-managed" }),
        BackupError::SettingsUnwritable => json!({ "error": "settings-unwritable" }),
        BackupError::Unavailable => json!({ "error": "unavailable" }),
    }
    .to_string()
}

/// Reads an error text; anything it cannot read is [`BackupError::Unavailable`].
pub fn error_from(t: &str) -> BackupError {
    let Ok(v) = parse(t) else {
        return BackupError::Unavailable;
    };
    let Ok(o) = object(&v, "error") else {
        return BackupError::Unavailable;
    };
    let Ok(kind) = text(o, "error") else {
        return BackupError::Unavailable;
    };
    match kind {
        "no-location" => BackupError::NoLocation,
        "not-connected" => BackupError::NotConnected,
        "unsuitable" => text(o, "reason")
            .and_then(reason_of)
            .map_or(BackupError::Unavailable, BackupError::Unsuitable),
        "already-running" => BackupError::AlreadyRunning,
        "not-running" => BackupError::NotRunning,
        "no-such-backup" => number(o, "id").map_or(BackupError::Unavailable, |i| {
            BackupError::NoSuchBackup(BackupId::new(i))
        }),
        "choice-required" => BackupError::ChoiceRequired,
        "not-readable" => text(o, "path")
            .ok()
            .and_then(|p| Path::parse(p).ok())
            .map_or(BackupError::Unavailable, BackupError::NotReadable),
        "settings-managed" => BackupError::SettingsManaged,
        "settings-unwritable" => BackupError::SettingsUnwritable,
        "failed" => text(o, "reason")
            .and_then(failure_of)
            .map_or(BackupError::Unavailable, BackupError::Failed),
        _ => BackupError::Unavailable,
    }
}

pub fn change_text(c: &Change) -> &'static str {
    match c {
        Change::Settings => "settings",
        Change::Status => "status",
    }
}

pub fn change_from(t: &str) -> Option<Change> {
    match t {
        "settings" => Some(Change::Settings),
        "status" => Some(Change::Status),
        _ => None,
    }
}

/// Counts in a form the tests can build from literals.
pub fn counts_of(files: u64, bytes: u64) -> Counts {
    Counts {
        files,
        bytes: Size::new(bytes),
    }
}
