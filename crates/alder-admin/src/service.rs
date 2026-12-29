//! The service's logic over ports: what a call does, in what order, and what it logs. No bus.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use crate::authority::{
    AsyncAuthority, Authority, EndProcess, Granted, authorise, authorise_async,
};
use crate::process::{Processes, deliver, precheck};
use crate::{AdminError, Caller, SignalKind};

/// What the journal is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Signal {
        caller: Caller,
        pid: u32,
        start_time: u64,
        signal: String,
        outcome: String,
    },
}

pub trait Journal {
    fn record(&mut self, event: Event);
}

/// Keeps what it is told.
#[derive(Clone, Debug, Default)]
pub struct MemJournal(pub Vec<Event>);

impl Journal for MemJournal {
    fn record(&mut self, event: Event) {
        self.0.push(event);
    }
}

/// The synchronous service side of the interface: each call comes with its caller.
pub trait Backend {
    /// `signal` is `terminate` or `kill`. `false` if there is no such process.
    fn signal_process(
        &mut self,
        caller: &Caller,
        pid: u32,
        start_time: u64,
        signal: &str,
    ) -> Result<bool, AdminError>;
}

/// A `'static` boxed future returning the `SignalProcess` outcome.
pub type SignalFuture = Pin<Box<dyn Future<Output = Result<bool, AdminError>>>>;

/// The asynchronous service side of the interface: handles each call without blocking the event
/// loop or holding mutable borrows across polkit authorisation.
pub trait AsyncBackend {
    /// `signal` is `terminate` or `kill`. `false` if there is no such process.
    fn signal_process(
        &self,
        caller: Caller,
        pid: u32,
        start_time: u64,
        signal: String,
    ) -> SignalFuture;
}

/// Makes text safe to show in a polkit dialog: control characters become spaces and it is cut.
pub fn display_safe(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(120)
        .collect()
}

/// A validated signal request awaiting polkit authorisation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingSignal {
    caller: Caller,
    pid: u32,
    start_time: u64,
    kind: SignalKind,
    signal_text: String,
    message: String,
}

impl PendingSignal {
    pub fn caller(&self) -> &Caller {
        &self.caller
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

/// Result of the unprivileged precheck step of `SignalProcess`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignalPrepared {
    /// No polkit check needed: refused or process already gone (already journalled).
    Done(Result<bool, AdminError>),
    /// Precheck passed; ask polkit, then pass the result to [`Service::finish_signal`].
    NeedsAuth(PendingSignal),
}

/// The real logic over any process table, authority and journal.
pub struct Service<P, A, J> {
    pub procs: P,
    pub authority: A,
    pub journal: J,
}

impl<P, A, J> Service<P, A, J> {
    pub fn new(procs: P, authority: A, journal: J) -> Self {
        Self {
            procs,
            authority,
            journal,
        }
    }
}

fn outcome<V>(r: &Result<V, AdminError>) -> String {
    match r {
        Ok(_) => "ok".to_owned(),
        Err(AdminError::Refused(x)) => format!("refused: {}", x.code()),
        Err(e) => e.to_string(),
    }
}

impl<P: Processes, A, J: Journal> Service<P, A, J> {
    fn record_signal(
        &mut self,
        caller: &Caller,
        pid: u32,
        start_time: u64,
        signal: &str,
        result: &Result<bool, AdminError>,
    ) {
        self.journal.record(Event::Signal {
            caller: caller.clone(),
            pid,
            start_time,
            signal: signal.chars().take(20).collect(),
            outcome: outcome(result),
        });
    }

    /// Runs the unprivileged precheck for `SignalProcess`. If the request is refused or the
    /// process is already gone, records the journal event and returns [`SignalPrepared::Done`].
    /// Otherwise returns [`SignalPrepared::NeedsAuth`] with the sanitised polkit message.
    pub fn prepare_signal(
        &mut self,
        caller: &Caller,
        pid: u32,
        start_time: u64,
        signal: &str,
    ) -> SignalPrepared {
        let kind = match SignalKind::parse(signal) {
            Ok(k) => k,
            Err(r) => {
                let result = Err(AdminError::Refused(r));
                self.record_signal(caller, pid, start_time, signal, &result);
                return SignalPrepared::Done(result);
            }
        };
        match precheck(&mut self.procs, pid, start_time) {
            Ok(Some(info)) => SignalPrepared::NeedsAuth(PendingSignal {
                caller: caller.clone(),
                pid,
                start_time,
                kind,
                signal_text: signal.chars().take(20).collect(),
                message: format!("End {}", display_safe(&info.name)),
            }),
            Ok(None) => {
                let result = Ok(false);
                self.record_signal(caller, pid, start_time, signal, &result);
                SignalPrepared::Done(result)
            }
            Err(e) => {
                let result = Err(e);
                self.record_signal(caller, pid, start_time, signal, &result);
                SignalPrepared::Done(result)
            }
        }
    }

    /// Finishes a prepared `SignalProcess` after polkit answered, records the journal event,
    /// and opens/signals the process only when `grant` is `Ok`.
    pub fn finish_signal(
        &mut self,
        pending: PendingSignal,
        grant: Result<Granted<EndProcess>, AdminError>,
    ) -> Result<bool, AdminError> {
        let result = match grant {
            Ok(g) => deliver(
                &mut self.procs,
                &g,
                pending.pid,
                pending.start_time,
                pending.kind,
            ),
            Err(e) => Err(e),
        };
        self.record_signal(
            &pending.caller,
            pending.pid,
            pending.start_time,
            &pending.signal_text,
            &result,
        );
        result
    }
}

impl<P: Processes, A: Authority, J: Journal> Backend for Service<P, A, J> {
    fn signal_process(
        &mut self,
        caller: &Caller,
        pid: u32,
        start_time: u64,
        signal: &str,
    ) -> Result<bool, AdminError> {
        match self.prepare_signal(caller, pid, start_time, signal) {
            SignalPrepared::Done(result) => result,
            SignalPrepared::NeedsAuth(pending) => {
                let grant = authorise::<EndProcess>(
                    &mut self.authority,
                    pending.caller(),
                    pending.message(),
                );
                self.finish_signal(pending, grant)
            }
        }
    }
}

/// Runs [`Service`] with an [`AsyncAuthority`], keeping `procs` and `journal` in a `RefCell`
/// that is borrowed only during the synchronous precheck and delivery steps, never across
/// polkit's `.await`.
pub struct AsyncService<P, A, J> {
    core: Rc<RefCell<Service<P, (), J>>>,
    pub authority: A,
}

impl<P, A, J> AsyncService<P, A, J> {
    pub fn new(procs: P, authority: A, journal: J) -> Self {
        Self {
            core: Rc::new(RefCell::new(Service::new(procs, (), journal))),
            authority,
        }
    }

    /// Briefly borrows the inner process table and journal (never hold across `.await`).
    pub fn with_core<R>(&self, f: impl FnOnce(&Service<P, (), J>) -> R) -> R {
        f(&self.core.borrow())
    }

    /// Briefly borrows the inner process table and journal mutably (never hold across `.await`).
    pub fn with_core_mut<R>(&self, f: impl FnOnce(&mut Service<P, (), J>) -> R) -> R {
        f(&mut self.core.borrow_mut())
    }
}

impl<P: Processes + 'static, A: AsyncAuthority, J: Journal + 'static> AsyncBackend
    for AsyncService<P, A, J>
{
    fn signal_process(
        &self,
        caller: Caller,
        pid: u32,
        start_time: u64,
        signal: String,
    ) -> SignalFuture {
        let prepared = self
            .core
            .borrow_mut()
            .prepare_signal(&caller, pid, start_time, &signal);
        match prepared {
            SignalPrepared::Done(result) => Box::pin(std::future::ready(result)),
            SignalPrepared::NeedsAuth(pending) => {
                let auth = authorise_async::<EndProcess>(
                    &self.authority,
                    pending.caller().clone(),
                    pending.message().to_owned(),
                );
                let core = Rc::clone(&self.core);
                Box::pin(async move {
                    let grant = auth.await;
                    core.borrow_mut().finish_signal(pending, grant)
                })
            }
        }
    }
}
