//! Polkit, as a port, and the token only a yes makes (AD3).

use std::cell::RefCell;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;

use crate::{AdminError, Caller};

/// What the helper does for a caller who has been authorised.
pub trait Action: sealed::Sealed {
    /// The polkit action id.
    const ID: &'static str;
}

/// `dev.alderlinux.admin.end-process`.
#[derive(Clone, Copy, Debug)]
pub struct EndProcess;

mod sealed {
    pub trait Sealed {}
    impl Sealed for super::EndProcess {}
}

impl Action for EndProcess {
    const ID: &'static str = "dev.alderlinux.admin.end-process";
}

/// What polkit said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Yes,
    /// No, or the dialog was cancelled.
    No,
}

/// Synchronous polkit port, used by unit tests and [`crate::FakeAdmin`].
pub trait Authority {
    fn check(
        &mut self,
        caller: &Caller,
        action_id: &str,
        message: &str,
    ) -> Result<Verdict, AdminError>;
}

/// A `'static` boxed future returning an authorisation verdict.
pub type AuthFuture = Pin<Box<dyn Future<Output = Result<Verdict, AdminError>>>>;

/// Asynchronous polkit port. The real one calls `org.freedesktop.PolicyKit1` without blocking
/// the event loop while the person types a password; `message` is what the dialog says
/// ("End packagekitd").
pub trait AsyncAuthority {
    fn check(&self, caller: Caller, action_id: &'static str, message: String) -> AuthFuture;
}

/// Proof that polkit said yes to action `A` for this call. Only [`authorise`] and
/// [`authorise_async`] make one, and nothing in this crate or outside it can build one another
/// way, so the functions that open and signal a process, which take one, cannot run without a yes.
#[derive(Debug)]
pub struct Granted<A: Action> {
    _action: PhantomData<A>,
}

/// Asks `authority` synchronously and returns the token on a yes. [`AdminError::NotAuthorized`]
/// on a no; an error from the authority is passed on (the helper could not ask).
pub fn authorise<A: Action>(
    authority: &mut dyn Authority,
    caller: &Caller,
    message: &str,
) -> Result<Granted<A>, AdminError> {
    match authority.check(caller, A::ID, message)? {
        Verdict::Yes => Ok(Granted {
            _action: PhantomData,
        }),
        Verdict::No => Err(AdminError::NotAuthorized),
    }
}

/// Starts an asynchronous check against `authority` and maps a yes to the token. `authority` is
/// borrowed only long enough to start the check, never across `.await`.
pub fn authorise_async<A: Action>(
    authority: &dyn AsyncAuthority,
    caller: Caller,
    message: String,
) -> Pin<Box<dyn Future<Output = Result<Granted<A>, AdminError>>>> {
    let check = authority.check(caller, A::ID, message);
    Box::pin(async move {
        match check.await? {
            Verdict::Yes => Ok(Granted {
                _action: PhantomData,
            }),
            Verdict::No => Err(AdminError::NotAuthorized),
        }
    })
}

/// An authority that answers from a script, and records what it was asked.
#[derive(Clone, Debug, Default)]
pub struct FakeAuthority {
    answers: Vec<Result<Verdict, AdminError>>,
    asked: Vec<(String, String)>,
}

impl FakeAuthority {
    pub fn saying(verdict: Verdict) -> Self {
        Self {
            answers: vec![Ok(verdict)],
            asked: Vec::new(),
        }
    }

    pub fn failing(error: AdminError) -> Self {
        Self {
            answers: vec![Err(error)],
            asked: Vec::new(),
        }
    }

    /// Answers one by one; the last answer repeats.
    pub fn scripted(answers: Vec<Result<Verdict, AdminError>>) -> Self {
        Self {
            answers,
            asked: Vec::new(),
        }
    }

    /// `(action id, message)` of every question, in order.
    pub fn asked(&self) -> &[(String, String)] {
        &self.asked
    }
}

impl Authority for FakeAuthority {
    fn check(
        &mut self,
        _caller: &Caller,
        action_id: &str,
        message: &str,
    ) -> Result<Verdict, AdminError> {
        self.asked.push((action_id.to_owned(), message.to_owned()));
        let index = self.asked.len().saturating_sub(1);
        self.answers
            .get(index)
            .or_else(|| self.answers.last())
            .cloned()
            .unwrap_or(Err(AdminError::Failed))
    }
}

impl AsyncAuthority for RefCell<FakeAuthority> {
    fn check(&self, caller: Caller, action_id: &'static str, message: String) -> AuthFuture {
        let result = self.borrow_mut().check(&caller, action_id, &message);
        Box::pin(std::future::ready(result))
    }
}
