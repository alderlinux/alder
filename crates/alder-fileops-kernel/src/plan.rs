//! `plan`: the steps for an operation, or a typed refusal.

use alloc::vec;
use alloc::vec::Vec;

use crate::name::fresh_name;
use crate::types::{
    Action, Answer, Conflict, Destination, EntryId, Kind, Name, Offered, Op, Plan, Policy, Refusal,
    ReplacePermit, Rest, SkipReason, Source, Step, Suggested, Target, Transfer,
};

/// Deterministic `Vec`-backed map for `no_std` / Aeneas translation (no `BTreeMap`).
struct VecMap<K, V>(Vec<(K, V)>);

impl<K, V> Default for VecMap<K, V> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<K: PartialEq, V> VecMap<K, V> {
    fn new() -> Self {
        Self(Vec::new())
    }

    fn get(&self, key: &K) -> Option<&V> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn contains_key(&self, key: &K) -> bool {
        self.0.iter().any(|(k, _)| k == key)
    }

    fn insert(&mut self, key: K, value: V) -> Option<V> {
        if let Some((_, existing)) = self.0.iter_mut().find(|(k, _)| *k == key) {
            return Some(core::mem::replace(existing, value));
        }
        self.0.push((key, value));
        None
    }
}

impl<K: PartialEq, V> VecMap<K, Vec<V>> {
    fn push_value(&mut self, key: K, value: V) {
        if let Some((_, list)) = self.0.iter_mut().find(|(k, _)| *k == key) {
            list.push(value);
        } else {
            self.0.push((key, vec![value]));
        }
    }
}

/// Deterministic `Vec`-backed set for `no_std` / Aeneas translation (no `BTreeSet`).
struct VecSet<T>(Vec<T>);

impl<T: PartialEq> VecSet<T> {
    fn new() -> Self {
        Self(Vec::new())
    }

    fn insert(&mut self, value: T) -> bool {
        if self.0.contains(&value) {
            return false;
        }
        self.0.push(value);
        true
    }
}

/// What a folder entry means for the entries inside it.
#[derive(Clone, Copy, Debug)]
enum Inside {
    /// The folder exists at the destination: children keep their own targets.
    Existing,
    /// The folder is new there: children have nothing to conflict with.
    Fresh,
    /// The folder is skipped.
    Skipped,
    /// The folder's conflict awaits an answer; carries the entry that asks.
    Held(EntryId),
}

fn valid_name(name: &Name) -> bool {
    !name.0.is_empty() && !name.0.iter().any(|b| *b == b'/' || *b == 0)
}

fn transfer_of(op: Op) -> Transfer {
    match op {
        Op::Copy | Op::Trash { .. } | Op::Delete(_) => Transfer::Copy,
        Op::Move { same_device: true } => Transfer::Rename,
        Op::Move { same_device: false } => Transfer::CopyThenRemove,
    }
}

/// The answers a conflict offers: Skip and Keep both always; Replace only for two files.
pub fn offered(conflict: Conflict) -> Offered {
    Offered {
        skip: true,
        replace: matches!(conflict, Conflict::Differs),
        keep_both: true,
        suggested: Suggested::KeepBoth,
    }
}

/// Checks the shape of the input. Every refusal about the input itself comes from here.
fn validate(sources: &[Source], dest: &Destination, policy: &Policy) -> Result<(), Refusal> {
    let mut index: VecMap<EntryId, usize> = VecMap::new();
    let mut siblings: VecSet<(Option<EntryId>, &Name)> = VecSet::new();
    for (i, s) in sources.iter().enumerate() {
        if index.insert(s.id, i).is_some() {
            return Err(Refusal::DuplicateEntry(s.id));
        }
        if !valid_name(&s.name) || s.taken.iter().any(|n| !valid_name(n)) {
            return Err(Refusal::BadName(s.id));
        }
        if let Some(p) = s.parent {
            let parent_ok = index
                .get(&p)
                .and_then(|j| sources.get(*j))
                .is_some_and(|ps| ps.kind == Kind::Folder);
            if !parent_ok {
                return Err(Refusal::BadParent(s.id));
            }
        }
        if !siblings.insert((s.parent, &s.name)) {
            return Err(Refusal::DuplicateName(s.id));
        }
    }
    if let (true, Some(first)) = (dest.taken.iter().any(|n| !valid_name(n)), sources.first()) {
        return Err(Refusal::BadName(first.id));
    }
    for (id, answer) in &policy.answers {
        if !index.contains_key(id) {
            return Err(Refusal::BadAnswer(*id));
        }
        if let Answer::Replace(permit) = answer
            && *permit != ReplacePermit::Entry(*id)
        {
            return Err(Refusal::BadAnswer(*id));
        }
    }
    if let (Some(Rest::Replace(permit)), Some(first)) = (policy.rest, sources.first())
        && permit != ReplacePermit::Rest
    {
        return Err(Refusal::BadAnswer(first.id));
    }
    Ok(())
}

/// F6: the selected folder the destination lies in, if any.
fn nesting(sources: &[Source], dest: &Destination) -> Result<Option<EntryId>, Refusal> {
    let Some(inside) = dest.inside_source else {
        return Ok(None);
    };
    let mut current = inside;
    // At most one step per entry: parents come before children, so this ends.
    for _ in 0..=sources.len() {
        let Some(entry) = sources.iter().find(|s| s.id == current) else {
            return Err(Refusal::UnknownEntry(current));
        };
        match entry.parent {
            Some(p) => current = p,
            None => return Ok(Some(entry.id)),
        }
    }
    Err(Refusal::UnknownEntry(inside))
}

/// The answer for a conflict: the entry's own, else the rest's.
fn answer_for(policy: &Policy, id: EntryId, conflict: Conflict) -> Option<Answer> {
    if let Some((_, a)) = policy.answers.iter().find(|(e, _)| *e == id) {
        return Some(*a);
    }
    match policy.rest? {
        Rest::Skip => Some(Answer::Skip),
        Rest::KeepBoth => Some(Answer::KeepBoth),
        Rest::Replace(permit) => match conflict {
            Conflict::Differs => Some(Answer::Replace(permit)),
            Conflict::KindMismatch => None,
        },
    }
}

/// Plans `op` on `sources` into `dest` under the answers in `policy`.
///
/// Total: every input has a result. There is one [`Step`] per source entry, in source order.
/// The plan never overwrites: [`Action::Replace`] appears only with the [`ReplacePermit`] of an
/// answer (F2); byte-identical files are skipped whatever the answers say (F3); the names
/// "Keep both" chooses are fresh and deterministic (F4); a destination inside a selected folder
/// is refused (F6). A conflict with no answer is an [`Action::Ask`] for that entry alone; the
/// other entries are planned as usual.
pub fn plan(
    op: Op,
    sources: &[Source],
    dest: &Destination,
    policy: &Policy,
) -> Result<Plan, Refusal> {
    validate(sources, dest, policy)?;
    match op {
        Op::Trash { available } => {
            if !available {
                return Err(Refusal::NoTrash);
            }
            return Ok(removal_plan(sources, |s| match s.parent {
                None => Action::Trash,
                Some(p) => Action::Within(p),
            }));
        }
        Op::Delete(permit) => {
            return Ok(removal_plan(sources, |_| Action::Unlink { permit }));
        }
        Op::Copy | Op::Move { .. } => {}
    }
    if let Some(top) = nesting(sources, dest)? {
        return Err(Refusal::IntoItself(top));
    }
    let ctx = Ctx {
        op,
        how: transfer_of(op),
        policy,
        sources,
    };
    let mut state = State::default();
    let mut steps = Vec::with_capacity(sources.len());

    for source in sources {
        let parent_inside = source.parent.and_then(|p| state.inside.get(&p).copied());
        let action = match (source.parent, parent_inside) {
            (Some(p), Some(Inside::Skipped)) => {
                state.inside.insert(source.id, Inside::Skipped);
                Action::Skip(SkipReason::Under(p))
            }
            (_, Some(Inside::Held(by))) => {
                state.inside.insert(source.id, Inside::Held(by));
                Action::Held(by)
            }
            (None, _) | (Some(_), Some(Inside::Existing | Inside::Fresh) | None) => {
                let target = match parent_inside {
                    Some(Inside::Fresh) => Target::Absent,
                    Some(Inside::Existing | Inside::Skipped | Inside::Held(_)) | None => {
                        source.target
                    }
                };
                // The names that exist, or will, where this entry is written.
                let existing: &[Name] = match (source.parent, parent_inside) {
                    (None, _) => &dest.taken,
                    (Some(p), Some(Inside::Existing)) => sources
                        .iter()
                        .find(|s| s.id == p)
                        .map_or(&[][..], |s| s.taken.as_slice()),
                    (Some(_), _) => &[],
                };
                decide(&ctx, &mut state, source, target, existing)?
            }
        };
        steps.push(Step {
            entry: source.id,
            action,
        });
    }
    Ok(Plan { steps })
}

/// One step per entry for the operations that have no destination.
fn removal_plan(sources: &[Source], action: impl Fn(&Source) -> Action) -> Plan {
    Plan {
        steps: sources
            .iter()
            .map(|s| Step {
                entry: s.id,
                action: action(s),
            })
            .collect(),
    }
}

/// The names that may not be chosen for an entry written under `parent`.
fn unavailable<'a>(
    parent: Option<EntryId>,
    existing: &'a [Name],
    sources: &'a [Source],
    chosen: &'a VecMap<Option<EntryId>, Vec<Name>>,
) -> Vec<&'a Name> {
    let mut names: Vec<&Name> = existing.iter().collect();
    names.extend(
        sources
            .iter()
            .filter(|s| s.parent == parent)
            .map(|s| &s.name),
    );
    if let Some(c) = chosen.get(&parent) {
        names.extend(c.iter());
    }
    names
}

/// What every entry's decision reads.
struct Ctx<'a> {
    op: Op,
    how: Transfer,
    policy: &'a Policy,
    sources: &'a [Source],
}

/// What the decisions so far have settled.
#[derive(Default)]
struct State {
    inside: VecMap<EntryId, Inside>,
    chosen: VecMap<Option<EntryId>, Vec<Name>>,
}

fn decide(
    ctx: &Ctx<'_>,
    state: &mut State,
    source: &Source,
    target: Target,
    existing: &[Name],
) -> Result<Action, Refusal> {
    let Ctx {
        op,
        how,
        policy,
        sources,
    } = *ctx;
    let is_folder = source.kind == Kind::Folder;
    let create = |name: Name| {
        if is_folder {
            Action::CreateFolder { name, how }
        } else {
            Action::Create {
                name,
                size: source.size,
                how,
            }
        }
    };
    let keep_both = |chosen: &mut VecMap<Option<EntryId>, Vec<Name>>| {
        let taken = unavailable(source.parent, existing, sources, chosen);
        let name =
            fresh_name(&source.name, is_folder, &taken).ok_or(Refusal::NoFreshName(source.id))?;
        chosen.push_value(source.parent, name.clone());
        Ok::<Action, Refusal>(create(name))
    };
    let fresh_inside = |state: &mut State, how: Inside| {
        if is_folder {
            state.inside.insert(source.id, how);
        }
    };

    match target {
        Target::Absent => {
            fresh_inside(state, Inside::Fresh);
            Ok(create(source.name.clone()))
        }
        Target::Itself => match op {
            Op::Copy | Op::Trash { .. } | Op::Delete(_) => {
                fresh_inside(state, Inside::Fresh);
                keep_both(&mut state.chosen)
            }
            Op::Move { .. } => {
                fresh_inside(state, Inside::Skipped);
                Ok(Action::Skip(SkipReason::SameLocation))
            }
        },
        Target::Exists {
            kind: Kind::Folder, ..
        } if is_folder => {
            fresh_inside(state, Inside::Existing);
            Ok(Action::Merge)
        }
        Target::Exists {
            kind: Kind::File,
            identical: true,
        } if !is_folder => Ok(Action::Skip(SkipReason::Identical)),
        Target::Exists { kind, .. } => {
            let conflict = if kind == Kind::File && !is_folder {
                Conflict::Differs
            } else {
                Conflict::KindMismatch
            };
            match answer_for(policy, source.id, conflict) {
                None => {
                    fresh_inside(state, Inside::Held(source.id));
                    Ok(Action::Ask(conflict))
                }
                Some(Answer::Skip) => {
                    fresh_inside(state, Inside::Skipped);
                    Ok(Action::Skip(SkipReason::Chosen))
                }
                Some(Answer::KeepBoth) => {
                    fresh_inside(state, Inside::Fresh);
                    keep_both(&mut state.chosen)
                }
                Some(Answer::Replace(permit)) => match conflict {
                    Conflict::Differs => Ok(Action::Replace {
                        size: source.size,
                        how,
                        permit,
                    }),
                    Conflict::KindMismatch => Err(Refusal::CannotReplace(source.id)),
                },
            }
        }
    }
}
