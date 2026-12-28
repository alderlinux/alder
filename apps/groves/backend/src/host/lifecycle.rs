//! The edge of the Start and entry reducer (`groves_model::coordinator`, #1031).
//!
//! The reducer decides; this module supplies what it assumes. One row for each managed grove
//! (a definition Groves made, whose container carries Groves' own identity label; never an
//! adopted box and never a match by name). Each row is seeded only from a reading of Podman
//! that was quiescent for it: no effect in flight when the reading began or ended, and no
//! other mutation (a stop) in between. A reply carries the generation of the row it was
//! dispatched for, and a reply for an earlier generation is dropped before the reducer sees
//! it. An effect is revalidated against the pinned container by its full id when it runs, and
//! success is only a fresh inspection that finds that container running.

use crate::engine::Engine;
use crate::host::server::{Event, Mailbox};
use crate::podman::Error as PodmanError;
use crate::service::roster::Grove;
use groves_core::definition::LABEL_ID;
use groves_core::wire::ContainerInspect;
use groves_kernel::{GroveId, GroveName};
use groves_model::coordinator::{
    self as co, Action, ContainerId, Effect, Intent, OwnerEpoch, Refusal, Report, Serial, Target,
};
use std::collections::HashMap;
use std::sync::Arc;

/// What a request comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Run this effect; replies to it carry this generation.
    Dispatch(Effect, u64),
    /// An effect for the same row is already in flight: this request waits for it.
    Joined(co::Job),
    /// Not admitted.
    Refused(Refusal),
}

/// What a reply comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Run the next effect.
    Next(Effect, u64),
    /// The job ended.
    Done(Effect, co::Outcome),
    /// Nothing: a stale reply, or one the reducer has no use for.
    Ignored,
}

struct Row {
    state: co::State,
    generation: u64,
    inflight: bool,
    /// Counts effects and other mutations: a reading is quiescent only if it did not move.
    touched: u64,
    /// A job ended without evidence of its effect. Only a successor can discharge it.
    uncertain: bool,
    /// Something else was done to the grove since the row was seeded: what the row believes
    /// is no longer known, and it admits nothing until a reading made after that seeds it again.
    stale: bool,
}

/// The reducer's rows.
pub struct Lifecycle {
    owner: OwnerEpoch,
    rows: HashMap<GroveId, Row>,
    generation: u64,
}

/// A container's full id, as the reducer addresses it.
#[must_use]
pub fn container_id(hex: &str) -> Option<ContainerId> {
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        let pair = hex.get(i * 2..i * 2 + 2)?;
        *slot = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(ContainerId(out))
}

/// The 64 hex digits of an id.
#[must_use]
pub fn hex(id: &ContainerId) -> String {
    id.0.iter().map(|b| format!("{b:02x}")).collect()
}

/// The target a managed grove's row is pinned to, or `None` for an adopted box, a grove with no
/// container, or a container that does not carry the grove's own identity label.
#[must_use]
pub fn target_of(grove: &Grove) -> Option<Target> {
    if grove.def.adopted {
        return None;
    }
    let container = grove.container.as_ref()?;
    if container.label(LABEL_ID) != Some(grove.def.id.as_str()) {
        return None;
    }
    Some(Target {
        name: grove.def.name.clone(),
        grove: grove.def.id.clone(),
        container: container_id(&container.id)?,
    })
}

/// The target a container is, read from its own inspection.
fn identity_of(inspect: &ContainerInspect) -> Option<Target> {
    let labels = inspect.config.labels.as_ref()?;
    Some(Target {
        name: GroveName::parse(inspect.name.trim_start_matches('/')).ok()?,
        grove: GroveId::parse(labels.get(LABEL_ID)?).ok()?,
        container: container_id(&inspect.id)?,
    })
}

impl Lifecycle {
    /// Rows for this owner. `epoch` is the runtime lock's holder number.
    #[must_use]
    pub fn new(epoch: u64) -> Self {
        Self {
            owner: OwnerEpoch(epoch),
            rows: HashMap::new(),
            generation: 0,
        }
    }

    /// What each row's counter is now: taken when a reading begins.
    #[must_use]
    pub fn marks(&self) -> HashMap<GroveId, u64> {
        self.rows
            .iter()
            .map(|(id, row)| (id.clone(), row.touched))
            .collect()
    }

    /// A reading of Podman arrived; it began when `marks` was taken. Every managed row with
    /// nothing in flight and nothing done to it since is made again from what was read. A row
    /// whose last job ended unknown is not: nothing here can discharge it.
    pub fn reconcile(&mut self, groves: &[Grove], marks: &HashMap<GroveId, u64>) {
        let mut seen = Vec::new();
        for grove in groves {
            let Some(target) = target_of(grove) else {
                continue;
            };
            seen.push(grove.def.id.clone());
            let quiet = match self.rows.get(&grove.def.id) {
                None => true,
                Some(row) => {
                    !row.inflight
                        && !row.uncertain
                        && marks.get(&grove.def.id).copied() == Some(row.touched)
                }
            };
            if !quiet {
                continue;
            }
            self.generation = self.generation.saturating_add(1);
            let (state, _) = co::step(co::State::new(self.owner), co::Event::Acquired(self.owner));
            let (state, _) = co::step(
                state,
                co::Event::Reconciled(self.owner, Serial(0), target, grove.state.clone()),
            );
            self.rows.insert(
                grove.def.id.clone(),
                Row {
                    state,
                    generation: self.generation,
                    inflight: false,
                    touched: 0,
                    uncertain: false,
                    stale: false,
                },
            );
        }
        // A grove that is gone has no row, unless a job is still running for it.
        self.rows
            .retain(|id, row| row.inflight || row.uncertain || seen.contains(id));
    }

    /// Whether a job is in flight for this grove.
    #[must_use]
    pub fn inflight(&self, id: &GroveId) -> bool {
        self.rows.get(id).is_some_and(|r| r.inflight)
    }

    /// Something other than a job of the reducer is being done to this grove (a stop): the next
    /// reading that began before it is not quiescent.
    pub fn touch(&mut self, id: &GroveId) {
        if let Some(row) = self.rows.get_mut(id) {
            row.touched = row.touched.saturating_add(1);
            row.stale = true;
        }
    }

    /// Ask for Start or entry of the grove pinned to `target`.
    pub fn request(&mut self, id: &GroveId, target: Target, intent: Intent) -> Verdict {
        let Some(row) = self.rows.get_mut(id).filter(|r| !r.stale) else {
            return Verdict::Refused(Refusal::Unavailable);
        };
        let (state, command) = co::step(
            row.state.clone(),
            co::Event::Request(self.owner, target, intent),
        );
        row.state = state;
        match command {
            co::Command::Dispatch(effect) => {
                row.inflight = true;
                row.touched = row.touched.saturating_add(1);
                Verdict::Dispatch(effect, row.generation)
            }
            co::Command::Joined(job) => Verdict::Joined(job),
            co::Command::Refused(why) => Verdict::Refused(why),
            co::Command::None | co::Command::Finished(..) => Verdict::Refused(Refusal::Unavailable),
        }
    }

    /// A worker's report for an effect it ran for generation `generation` of this row.
    pub fn reply(&mut self, id: &GroveId, generation: u64, effect: Effect, report: Report) -> Step {
        let Some(row) = self.rows.get_mut(id).filter(|r| r.generation == generation) else {
            return Step::Ignored;
        };
        let (state, command) = co::step(row.state.clone(), co::Event::Reply(effect, report));
        row.state = state;
        match command {
            co::Command::Dispatch(next) => {
                row.touched = row.touched.saturating_add(1);
                Step::Next(next, row.generation)
            }
            co::Command::Finished(done, outcome) => {
                row.inflight = false;
                row.touched = row.touched.saturating_add(1);
                row.uncertain = outcome == co::Outcome::Unknown;
                Step::Done(done, outcome)
            }
            co::Command::None | co::Command::Joined(_) | co::Command::Refused(_) => Step::Ignored,
        }
    }

    /// The owner is no more: no row admits a request, and an effect still running reports into
    /// the reducer's refusal. What was in flight is unknown.
    pub fn lost(&mut self) -> Vec<(GroveId, Effect)> {
        let mut ended = Vec::new();
        for (id, row) in &mut self.rows {
            let (state, command) = co::step(row.state.clone(), co::Event::Lost(self.owner));
            row.state = state;
            if let co::Command::Finished(effect, _) = command {
                row.inflight = false;
                row.uncertain = true;
                ended.push((id.clone(), effect));
            }
        }
        ended
    }
}

/// Carry out an effect on its own thread and report to `mail`.
pub fn run<M: Mailbox>(engine: Arc<Engine>, mail: M, id: GroveId, generation: u64, effect: Effect) {
    crate::service::jobs::spawn(move || {
        let report = match effect.action {
            Action::Start => start(&engine, &effect.target),
            Action::Inspect => inspect(&engine, &effect.target),
        };
        mail.post(Event::Reply {
            id,
            generation,
            effect,
            report,
        });
    });
}

/// Revalidate the pinned container by its full id, start it unless it is already up, and wait for
/// Podman to say it runs. A start whose outcome cannot be told is `Unknown`, never `Failed`.
fn start(engine: &Engine, target: &Target) -> Report {
    let full = hex(&target.container);
    let uses_groves_init = match engine.client.inspect_container(&full) {
        Ok(found) if identity_of(&found).as_ref() == Some(target) => {
            if found.state.running {
                return Report::Started;
            }
            found
                .config
                .labels
                .as_ref()
                .is_some_and(|l| l.contains_key(groves_core::spec::LABEL_INIT))
        }
        // Gone, or another container under the same name: nothing is started for this selection.
        Ok(_) | Err(_) => return Report::Failed,
    };
    if !uses_groves_init && engine.prepare_scripts().is_err() {
        return Report::Failed;
    }
    match engine.client.start_container(&full) {
        Ok(()) => {
            engine.wait_running(&full);
            engine.seed_shell_profile(&full);
            Report::Started
        }
        Err(PodmanError::Api { .. }) => Report::Failed,
        // The request may have been carried out: only a fresh inspection can say.
        Err(_) => Report::Unknown,
    }
}

/// A fresh inspection of the pinned container: it is the same container, and it runs.
fn inspect(engine: &Engine, target: &Target) -> Report {
    match engine.client.inspect_container(&hex(&target.container)) {
        Ok(found) => match identity_of(&found) {
            Some(actual) if found.state.running => Report::Ready(actual),
            _ => Report::Failed,
        },
        // A read has no effect to be unsure of.
        Err(_) => Report::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use groves_core::definition::{Definition, Options};
    use groves_core::wire::ContainerSummary;

    const LIST: &str = include_str!("../../tests/fixtures/list.json");

    fn grove(adopted: bool) -> Grove {
        let containers: Vec<ContainerSummary> = serde_json::from_str(LIST).expect("the fixture");
        let container = containers.into_iter().next().expect("one container");
        let def = Definition {
            id: GroveId::parse("0123456789abcdef0123456789abcdef").expect("id"),
            name: GroveName::parse("groves-fixture").expect("name"),
            image: groves_kernel::ImageRef::parse("docker.io/library/alpine:3.21").expect("image"),
            options: Options::default(),
            adopted,
        };
        let mut grove = Grove::new(def, Some(container));
        grove.state = groves_kernel::State::Stopped;
        grove
    }

    fn rows(groves: &[Grove]) -> Lifecycle {
        let mut lifecycle = Lifecycle::new(7);
        lifecycle.reconcile(groves, &HashMap::new());
        lifecycle
    }

    #[test]
    fn only_a_managed_grove_with_its_own_label_has_a_row() {
        assert!(target_of(&grove(false)).is_some());
        assert!(
            target_of(&grove(true)).is_none(),
            "an adopted box is never managed"
        );
        let mut other = grove(false);
        if let Some(c) = other.container.as_mut() {
            c.labels = None;
        }
        assert!(target_of(&other).is_none(), "no label, no match by name");
        let mut short = grove(false);
        if let Some(c) = short.container.as_mut() {
            c.id = "c9399125".into();
        }
        assert!(target_of(&short).is_none(), "a short id is not an address");
    }

    #[test]
    fn a_container_id_is_all_sixty_four_digits_or_nothing() {
        let full = "c9399125cedeeadaffe5715ad3cf0af8bfc8ea8963950ea61529ab56ab35a3a0";
        assert_eq!(container_id(full).map(|c| hex(&c)).as_deref(), Some(full));
        assert_eq!(container_id(&full[..63]), None);
        assert_eq!(container_id(&full.replace('c', "z")), None);
    }

    /// GA2: a reply for the row as it was before it was made again is dropped, even for an
    /// effect that equals the one the new row has in flight.
    #[test]
    fn ga2_a_reply_from_an_earlier_generation_is_inert() {
        let groves = [grove(false)];
        let id = groves[0].def.id.clone();
        let target = target_of(&groves[0]).expect("a target");
        let mut lifecycle = rows(&groves);
        let Verdict::Dispatch(first, old) = lifecycle.request(&id, target.clone(), Intent::Start)
        else {
            panic!("a start is dispatched");
        };
        assert!(matches!(
            lifecycle.reply(&id, old, first.clone(), Report::Failed),
            Step::Done(_, co::Outcome::Failed)
        ));
        // Read again: a new row with a new generation, and the same first serial.
        let marks = lifecycle.marks();
        lifecycle.reconcile(&groves, &marks);
        let Verdict::Dispatch(second, new) = lifecycle.request(&id, target, Intent::Start) else {
            panic!("a second start is dispatched");
        };
        assert_eq!(first, second, "the same effect, serial and all");
        assert_ne!(old, new);
        // The first job's late reply cannot finish the second.
        assert_eq!(
            lifecycle.reply(&id, old, second.clone(), Report::Started),
            Step::Ignored
        );
        assert!(lifecycle.inflight(&id));
        assert!(matches!(
            lifecycle.reply(&id, new, second, Report::Started),
            Step::Next(..)
        ));
    }

    #[test]
    fn a_row_something_else_touched_admits_nothing_until_it_is_read_again() {
        let groves = [grove(false)];
        let id = groves[0].def.id.clone();
        let target = target_of(&groves[0]).expect("a target");
        let mut lifecycle = rows(&groves);
        let before = lifecycle.marks();
        lifecycle.touch(&id);
        assert_eq!(
            lifecycle.request(&id, target.clone(), Intent::Start),
            Verdict::Refused(Refusal::Unavailable)
        );
        // A reading that began before the touch does not make it quiet; one after does.
        lifecycle.reconcile(&groves, &before);
        assert_eq!(
            lifecycle.request(&id, target.clone(), Intent::Start),
            Verdict::Refused(Refusal::Unavailable)
        );
        let after = lifecycle.marks();
        lifecycle.reconcile(&groves, &after);
        assert!(matches!(
            lifecycle.request(&id, target, Intent::Start),
            Verdict::Dispatch(..)
        ));
    }

    #[test]
    fn an_unknown_outcome_is_not_discharged_by_a_reading() {
        let groves = [grove(false)];
        let id = groves[0].def.id.clone();
        let target = target_of(&groves[0]).expect("a target");
        let mut lifecycle = rows(&groves);
        let Verdict::Dispatch(effect, generation) =
            lifecycle.request(&id, target.clone(), Intent::Start)
        else {
            panic!("dispatched");
        };
        assert!(matches!(
            lifecycle.reply(&id, generation, effect, Report::Unknown),
            Step::Done(_, co::Outcome::Unknown)
        ));
        let marks = lifecycle.marks();
        lifecycle.reconcile(&groves, &marks);
        assert_eq!(
            lifecycle.request(&id, target, Intent::Start),
            Verdict::Refused(Refusal::Unavailable)
        );
    }

    #[test]
    fn a_lost_owner_admits_nothing_and_what_was_in_flight_is_unknown() {
        let groves = [grove(false)];
        let id = groves[0].def.id.clone();
        let target = target_of(&groves[0]).expect("a target");
        let mut lifecycle = rows(&groves);
        let Verdict::Dispatch(effect, generation) =
            lifecycle.request(&id, target.clone(), Intent::Start)
        else {
            panic!("dispatched");
        };
        assert_eq!(lifecycle.lost().len(), 1);
        assert_eq!(
            lifecycle.request(&id, target, Intent::Start),
            Verdict::Refused(Refusal::Unavailable)
        );
        // The effect's late report goes nowhere: no inspection follows it.
        assert_eq!(
            lifecycle.reply(&id, generation, effect, Report::Started),
            Step::Ignored
        );
    }
}
