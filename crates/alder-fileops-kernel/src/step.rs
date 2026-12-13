//! `step`: a running plan as a machine. `step(job, event) -> (job, command)`.
//!
//! The driver (the job machine in `alder-fileops`) carries out each [`Command`] and reports
//! what happened as an [`Event`]. One effect is in flight at a time. The machine guarantees:
//!
//! - F5 `move_conserves`: a cross-device move removes a source only after `Synced` for its
//!   copy, so each entry is in at least one place at every step ([`Job::placement`]);
//! - F7 `trash_is_not_delete`: [`Op::Trash`] never produces [`Command::Unlink`]; only an
//!   [`Op::Delete`] carrying a [`DeletePermit`] does;
//! - F10 `progress_conserved`: [`progress`] partitions the entries, so done, waiting, skipped,
//!   failed and awaiting always sum to the total; an unanswered conflict holds its own entry
//!   while the rest goes on.
//!
//! Assumption: a copy that fails leaves no destination behind (the adapter cleans up). If it
//! did, the source would still be there and nothing is lost.

use alloc::vec::Vec;

use crate::plan::plan;
use crate::types::{
    Action, Answer, Conflict, DeletePermit, Destination, EntryId, Op, Plan, Policy, Refusal,
    ReplacePermit, Rest, Source, Transfer,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Waiting,
    Transferring,
    Syncing,
    /// A folder created by a move: its children are being moved; the source folder goes last.
    Open,
    Removing,
    Awaiting(Conflict),
    Done,
    Skipped,
    Failed,
}

impl Phase {
    fn is_resolved(self) -> bool {
        matches!(self, Phase::Done | Phase::Skipped | Phase::Failed)
    }

    fn in_flight(self) -> bool {
        matches!(self, Phase::Transferring | Phase::Syncing | Phase::Removing)
    }
}

#[derive(Clone, Debug)]
struct Item {
    entry: EntryId,
    parent: Option<EntryId>,
    size: u64,
    action: Action,
    phase: Phase,
    at_source: bool,
    at_dest: bool,
}

/// A running job: the inputs (so an answer can re-plan what has not started) and the state of
/// every entry.
#[derive(Clone, Debug)]
pub struct Job {
    op: Op,
    sources: Vec<Source>,
    dest: Destination,
    policy: Policy,
    items: Vec<Item>,
}

/// What the driver reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Give me the next command.
    Pump,
    /// The effect of the last command for this entry happened.
    Completed(EntryId),
    /// The copy of this entry is durable.
    Synced(EntryId),
    /// The last command for this entry failed.
    Failed(EntryId),
    /// The last command for this entry failed because the place it works in is gone (a drive
    /// pulled out, a connection lost). This entry fails; every entry that has not started is
    /// skipped, not tried, so the person gets one reason and the machine stops asking a place
    /// that cannot answer.
    Lost(EntryId),
    /// The user answered a conflict.
    Answered(EntryId, Answer),
    /// The user ticked "do the same for the rest": the answer for every later conflict. Sent
    /// after the `Answered` of the conflict that was on screen.
    AnsweredRest(Rest),
}

/// What the driver must do next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Create, copy, rename or replace: the plan's action for this entry.
    Transfer {
        entry: EntryId,
        action: Action,
    },
    /// Make the copy of this entry durable, then report `Synced`.
    Sync(EntryId),
    /// Remove the source of this entry (a folder: it is empty of what was moved).
    RemoveSource(EntryId),
    Trash(EntryId),
    Unlink(EntryId, DeletePermit),
    /// Show the conflict dialog for this entry; the rest of the job goes on meanwhile.
    Ask(EntryId, Conflict),
    /// Nothing to do until an effect completes or an answer arrives.
    Idle,
    /// Every entry is resolved.
    Finished,
}

/// The numbers the header ring shows. `done + waiting + skipped + failed + awaiting == total`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub total: usize,
    pub done: usize,
    pub waiting: usize,
    pub skipped: usize,
    pub failed: usize,
    pub awaiting: usize,
    pub bytes_total: u64,
    pub bytes_done: u64,
}

impl Job {
    /// Plans and starts a job. The plan's refusal is the job's.
    pub fn start(
        op: Op,
        sources: Vec<Source>,
        dest: Destination,
        policy: Policy,
    ) -> Result<Job, Refusal> {
        let planned = plan(op, &sources, &dest, &policy)?;
        let items = items_of(&planned, &sources);
        Ok(Job {
            op,
            sources,
            dest,
            policy,
            items,
        })
    }

    /// Where an entry's bytes are: `(at_source, at_dest)`. For a move, at least one is true at
    /// every step (F5).
    pub fn placement(&self, entry: EntryId) -> Option<(bool, bool)> {
        self.items
            .iter()
            .find(|i| i.entry == entry)
            .map(|i| (i.at_source, i.at_dest))
    }

    pub fn entries(&self) -> impl Iterator<Item = EntryId> + '_ {
        self.items.iter().map(|i| i.entry)
    }

    pub fn op(&self) -> Op {
        self.op
    }
}

fn items_of(planned: &Plan, sources: &[Source]) -> Vec<Item> {
    planned
        .steps
        .iter()
        .zip(sources)
        .map(|(step, source)| Item {
            entry: step.entry,
            parent: source.parent,
            size: source.size,
            action: step.action.clone(),
            phase: Phase::Waiting,
            at_source: true,
            at_dest: false,
        })
        .collect()
}

/// Done, waiting, skipped, failed and awaiting: every entry is in exactly one (F10).
pub fn progress(job: &Job) -> Progress {
    let mut p = Progress {
        total: job.items.len(),
        done: 0,
        waiting: 0,
        skipped: 0,
        failed: 0,
        awaiting: 0,
        bytes_total: 0,
        bytes_done: 0,
    };
    for item in &job.items {
        p.bytes_total = p.bytes_total.saturating_add(item.size);
        match item.phase {
            Phase::Done => {
                p.done = p.done.saturating_add(1);
                p.bytes_done = p.bytes_done.saturating_add(item.size);
            }
            Phase::Skipped => p.skipped = p.skipped.saturating_add(1),
            Phase::Failed => p.failed = p.failed.saturating_add(1),
            Phase::Awaiting(_) => p.awaiting = p.awaiting.saturating_add(1),
            Phase::Waiting
            | Phase::Transferring
            | Phase::Syncing
            | Phase::Open
            | Phase::Removing => p.waiting = p.waiting.saturating_add(1),
        }
    }
    p
}

fn index_of(job: &Job, entry: EntryId) -> Option<usize> {
    job.items.iter().position(|i| i.entry == entry)
}

fn phase_of(job: &Job, entry: EntryId) -> Option<Phase> {
    job.items.iter().find(|i| i.entry == entry).map(|i| i.phase)
}

/// Whether `item` lies inside `ancestor`.
fn is_inside(job: &Job, item: &Item, ancestor: EntryId) -> bool {
    let mut current = item.parent;
    // Parents come first, so the walk is at most as long as the list.
    for _ in 0..job.items.len() {
        match current {
            Some(p) if p == ancestor => return true,
            Some(p) => {
                current = job
                    .items
                    .iter()
                    .find(|i| i.entry == p)
                    .and_then(|i| i.parent)
            }
            None => return false,
        }
    }
    false
}

fn set_phase(job: &mut Job, index: usize, phase: Phase) {
    if let Some(item) = job.items.get_mut(index) {
        item.phase = phase;
    }
}

/// Marks everything inside `folder` that has not started as `phase`.
fn settle_inside(job: &mut Job, folder: EntryId, phase: Phase) {
    let inside: Vec<usize> = job
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| {
            !i.phase.in_flight() && !i.phase.is_resolved() && is_inside(job, i, folder)
        })
        .map(|(n, _)| n)
        .collect();
    for n in inside {
        set_phase(job, n, phase);
    }
}

fn parent_ready(job: &Job, item: &Item) -> bool {
    match item.parent {
        None => true,
        Some(p) => matches!(
            phase_of(job, p),
            Some(Phase::Done | Phase::Open | Phase::Removing)
        ),
    }
}

fn all_resolved_below(job: &Job, folder: EntryId) -> bool {
    job.items
        .iter()
        .filter(|i| is_inside(job, i, folder))
        .all(|i| i.phase.is_resolved())
}

fn all_done_below(job: &Job, folder: EntryId) -> bool {
    job.items
        .iter()
        .filter(|i| is_inside(job, i, folder))
        .all(|i| i.phase == Phase::Done)
}

fn is_move(op: Op) -> bool {
    matches!(op, Op::Move { .. })
}

/// The next command, advancing entries that need no effect on the way. Scans again while a scan
/// settles something, so a folder whose last child was just skipped is seen in the same call.
fn pump(mut job: Job) -> (Job, Command) {
    // Each pass resolves at least one more entry or stops, so the count of entries bounds it.
    for _ in 0..job.items.len().saturating_add(1) {
        let before = job.items.iter().map(|i| i.phase).collect::<Vec<_>>();
        let (next, command) = pass(job);
        job = next;
        let after = job.items.iter().map(|i| i.phase).collect::<Vec<_>>();
        let settled_more = before != after;
        if !matches!(command, Command::Idle | Command::Finished) || !settled_more {
            return (job, command);
        }
    }
    pass(job)
}

fn pass(mut job: Job) -> (Job, Command) {
    if job.items.iter().any(|i| i.phase.in_flight()) {
        return (job, Command::Idle);
    }
    let deleting = matches!(job.op, Op::Delete(_));
    let count = job.items.len();
    for step in 0..count {
        // Permanent deletion goes children first; everything else, parents first.
        let n = if deleting {
            count.saturating_sub(step).saturating_sub(1)
        } else {
            step
        };
        let Some(item) = job.items.get(n).cloned() else {
            continue;
        };
        match (item.phase, &item.action) {
            (Phase::Waiting, Action::Skip(_)) => set_phase(&mut job, n, Phase::Skipped),
            (Phase::Waiting, Action::Within(p)) => match phase_of(&job, *p) {
                Some(Phase::Done) => set_phase(&mut job, n, Phase::Done),
                Some(Phase::Failed) => set_phase(&mut job, n, Phase::Failed),
                Some(Phase::Skipped) => set_phase(&mut job, n, Phase::Skipped),
                Some(_) | None => {}
            },
            (Phase::Waiting, Action::Held(_)) => {}
            (Phase::Waiting, Action::Ask(conflict)) => {
                set_phase(&mut job, n, Phase::Awaiting(*conflict));
                let entry = item.entry;
                return (job, Command::Ask(entry, *conflict));
            }
            (Phase::Waiting, Action::Merge) => {
                if parent_ready(&job, &item) {
                    let next = if is_move(job.op) {
                        Phase::Open
                    } else {
                        Phase::Done
                    };
                    set_phase(&mut job, n, next);
                    if let Some(i) = job.items.get_mut(n) {
                        i.at_dest = true;
                    }
                } else if let Some(p) = item.parent.and_then(|p| phase_of(&job, p)) {
                    inherit(&mut job, n, p);
                }
            }
            (
                Phase::Waiting,
                Action::Create { .. } | Action::CreateFolder { .. } | Action::Replace { .. },
            ) => {
                if parent_ready(&job, &item) {
                    set_phase(&mut job, n, Phase::Transferring);
                    let command = Command::Transfer {
                        entry: item.entry,
                        action: item.action.clone(),
                    };
                    return (job, command);
                } else if let Some(p) = item.parent.and_then(|p| phase_of(&job, p)) {
                    inherit(&mut job, n, p);
                }
            }
            (Phase::Waiting, Action::Trash) => {
                set_phase(&mut job, n, Phase::Transferring);
                return (job, Command::Trash(item.entry));
            }
            (Phase::Waiting, Action::Unlink { permit }) => {
                set_phase(&mut job, n, Phase::Removing);
                return (job, Command::Unlink(item.entry, *permit));
            }
            (Phase::Open, _) => {
                if all_resolved_below(&job, item.entry) {
                    if all_done_below(&job, item.entry) {
                        set_phase(&mut job, n, Phase::Removing);
                        return (job, Command::RemoveSource(item.entry));
                    }
                    // Something inside was skipped or failed: the source folder still holds it.
                    set_phase(&mut job, n, Phase::Done);
                }
            }
            (
                Phase::Transferring
                | Phase::Syncing
                | Phase::Removing
                | Phase::Awaiting(_)
                | Phase::Done
                | Phase::Skipped
                | Phase::Failed,
                _,
            ) => {}
        }
    }
    let unresolved = job.items.iter().any(|i| !i.phase.is_resolved());
    if unresolved {
        (job, Command::Idle)
    } else {
        (job, Command::Finished)
    }
}

/// An entry whose parent ended without creating the folder follows it.
fn inherit(job: &mut Job, n: usize, parent: Phase) {
    match parent {
        Phase::Failed => set_phase(job, n, Phase::Failed),
        Phase::Skipped => set_phase(job, n, Phase::Skipped),
        Phase::Waiting
        | Phase::Transferring
        | Phase::Syncing
        | Phase::Open
        | Phase::Removing
        | Phase::Awaiting(_)
        | Phase::Done => {}
    }
}

fn how_of(action: &Action) -> Option<Transfer> {
    match action {
        Action::Create { how, .. }
        | Action::CreateFolder { how, .. }
        | Action::Replace { how, .. } => Some(*how),
        Action::Merge
        | Action::Skip(_)
        | Action::Trash
        | Action::Unlink { .. }
        | Action::Within(_)
        | Action::Ask(_)
        | Action::Held(_) => None,
    }
}

/// The machine. Total: every job and event has a result; an event that does not fit the entry's
/// phase changes nothing.
pub fn step(mut job: Job, event: Event) -> (Job, Command) {
    match event {
        Event::Pump => pump(job),
        Event::Completed(entry) => {
            let Some(n) = index_of(&job, entry) else {
                return (job, Command::Idle);
            };
            let Some(item) = job.items.get(n).cloned() else {
                return (job, Command::Idle);
            };
            match item.phase {
                Phase::Transferring => {
                    let how = how_of(&item.action);
                    let folder = matches!(item.action, Action::CreateFolder { .. });
                    let moving = is_move(job.op);
                    if let Some(i) = job.items.get_mut(n) {
                        match (&item.action, how) {
                            (Action::Trash, _) => {
                                i.at_source = false;
                                i.phase = Phase::Done;
                            }
                            (_, Some(Transfer::Rename)) => {
                                i.at_dest = true;
                                i.at_source = false;
                                i.phase = if folder && moving {
                                    Phase::Open
                                } else {
                                    Phase::Done
                                };
                            }
                            (_, Some(Transfer::CopyThenRemove)) if !folder => {
                                i.at_dest = true;
                                i.phase = Phase::Syncing;
                            }
                            (_, Some(Transfer::CopyThenRemove)) => {
                                i.at_dest = true;
                                i.phase = Phase::Open;
                            }
                            (_, Some(Transfer::Copy) | None) => {
                                // A copy is not done until it is durable: a stick pulled or a
                                // connection cut right after "done" must not lose it (#849).
                                i.at_dest = true;
                                i.phase = Phase::Syncing;
                            }
                        }
                    }
                    if matches!(job.items.get(n).map(|i| i.phase), Some(Phase::Syncing)) {
                        return (job, Command::Sync(entry));
                    }
                    pump(job)
                }
                Phase::Removing => {
                    if let Some(i) = job.items.get_mut(n) {
                        i.at_source = false;
                        i.phase = Phase::Done;
                    }
                    pump(job)
                }
                Phase::Waiting
                | Phase::Syncing
                | Phase::Open
                | Phase::Awaiting(_)
                | Phase::Done
                | Phase::Skipped
                | Phase::Failed => (job, Command::Idle),
            }
        }
        Event::Synced(entry) => {
            let Some(n) = index_of(&job, entry) else {
                return (job, Command::Idle);
            };
            if phase_of(&job, entry) == Some(Phase::Syncing) {
                let removes = job
                    .items
                    .get(n)
                    .and_then(|i| how_of(&i.action))
                    .is_some_and(|how| how == Transfer::CopyThenRemove);
                if removes {
                    set_phase(&mut job, n, Phase::Removing);
                    (job, Command::RemoveSource(entry))
                } else {
                    set_phase(&mut job, n, Phase::Done);
                    pump(job)
                }
            } else {
                (job, Command::Idle)
            }
        }
        Event::Failed(entry) => {
            let Some(n) = index_of(&job, entry) else {
                return (job, Command::Idle);
            };
            let phase = job.items.get(n).map(|i| i.phase);
            if let Some(p) = phase
                && !p.is_resolved()
            {
                if let Some(i) = job.items.get_mut(n) {
                    if p == Phase::Transferring {
                        // A failed copy leaves nothing at the destination (the adapter cleans up).
                        i.at_dest = false;
                    }
                    i.phase = Phase::Failed;
                }
                settle_inside(&mut job, entry, Phase::Failed);
            }
            pump(job)
        }
        Event::Lost(entry) => {
            let Some(n) = index_of(&job, entry) else {
                return (job, Command::Idle);
            };
            let phase = job.items.get(n).map(|i| i.phase);
            if let Some(p) = phase
                && !p.is_resolved()
                && let Some(i) = job.items.get_mut(n)
            {
                if p == Phase::Transferring {
                    i.at_dest = false;
                }
                i.phase = Phase::Failed;
            }
            // Nothing else is in flight (the driver runs one effect at a time), so everything
            // unresolved is waiting, open or awaiting an answer; none of it is tried again.
            for i in job.items.iter_mut() {
                if !i.phase.is_resolved() && !i.phase.in_flight() {
                    i.phase = Phase::Skipped;
                }
            }
            pump(job)
        }
        Event::AnsweredRest(rest) => {
            if matches!(rest, Rest::Replace(permit) if permit != ReplacePermit::Rest) {
                return (job, Command::Idle);
            }
            let mut policy = job.policy.clone();
            policy.rest = Some(rest);
            replan(job, policy)
        }
        Event::Answered(entry, answer) => {
            let Some(n) = index_of(&job, entry) else {
                return (job, Command::Idle);
            };
            if !matches!(job.items.get(n).map(|i| i.phase), Some(Phase::Awaiting(_))) {
                return (job, Command::Idle);
            }
            let mut policy = job.policy.clone();
            policy.answers.push((entry, answer));
            replan(job, policy)
        }
    }
}

/// Plans again with `policy` and updates every entry that has not started; entries in flight or
/// finished keep what they have. A policy the plan refuses is not adopted.
fn replan(mut job: Job, policy: Policy) -> (Job, Command) {
    match plan(job.op, &job.sources, &job.dest, &policy) {
        Err(_) => (job, Command::Idle),
        Ok(replanned) => {
            job.policy = policy;
            for (item, step) in job.items.iter_mut().zip(replanned.steps) {
                if matches!(item.phase, Phase::Waiting | Phase::Awaiting(_)) {
                    item.action = step.action;
                    item.phase = Phase::Waiting;
                }
            }
            pump(job)
        }
    }
}
