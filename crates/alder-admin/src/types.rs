//! Answers and refusals.

use std::fmt;

/// Why a request was refused. The code is what the error message begins with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A process that may not be signalled: pid 0, pid 1, a kernel thread, the helper itself.
    ProtectedProcess,
    /// A signal other than `terminate` or `kill`.
    BadSignal,
}

impl Refusal {
    pub fn code(self) -> &'static str {
        match self {
            Refusal::ProtectedProcess => "protected-process",
            Refusal::BadSignal => "bad-signal",
        }
    }

    /// The reason a message begins with, if it begins with one.
    pub fn from_message(message: &str) -> Option<Refusal> {
        let code = message.split([':', ' ']).next()?;
        [Refusal::ProtectedProcess, Refusal::BadSignal]
            .into_iter()
            .find(|r| r.code() == code)
    }
}

/// How a call failed. On every failure no signal was sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdminError {
    /// Polkit said no, the person cancelled, or the caller is not an administrator.
    NotAuthorized,
    Refused(Refusal),
    /// Something else went wrong (no signal was sent).
    Failed,
    /// The helper cannot be reached. Only a client says this.
    Unreachable,
}

impl fmt::Display for AdminError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AdminError::NotAuthorized => f.write_str("not authorised"),
            AdminError::Refused(r) => write!(f, "refused: {}", r.code()),
            AdminError::Failed => f.write_str("failed"),
            AdminError::Unreachable => f.write_str("the helper cannot be reached"),
        }
    }
}

impl std::error::Error for AdminError {}

/// Which signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalKind {
    Terminate,
    Kill,
}

impl SignalKind {
    pub fn parse(text: &str) -> Result<SignalKind, Refusal> {
        match text {
            "terminate" => Ok(SignalKind::Terminate),
            "kill" => Ok(SignalKind::Kill),
            _ => Err(Refusal::BadSignal),
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            SignalKind::Terminate => "terminate",
            SignalKind::Kill => "kill",
        }
    }
}

/// Who is calling, as the bus says. Used for polkit and the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
    /// The unique bus name (`:1.42`): polkit's subject.
    pub bus_name: String,
    pub uid: Option<u32>,
    pub pid: Option<u32>,
}
