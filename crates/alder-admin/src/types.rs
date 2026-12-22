//! Answers, refusals and the request's bounds.

use std::fmt;

/// The most bytes one write takes (8 MiB).
pub const MAX_BYTES: usize = 8 * 1024 * 1024;

/// Why a request was refused. The code is what the error message begins with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    OutsideEtc,
    BadPath,
    IsALink,
    NotAFile,
    TooLarge,
    /// A process that may not be signalled: pid 1, a kernel thread, the helper itself.
    ProtectedProcess,
    /// A signal other than `terminate` or `kill`.
    BadSignal,
}

impl Refusal {
    pub fn code(self) -> &'static str {
        match self {
            Refusal::OutsideEtc => "outside-etc",
            Refusal::BadPath => "bad-path",
            Refusal::IsALink => "is-a-link",
            Refusal::NotAFile => "not-a-file",
            Refusal::TooLarge => "too-large",
            Refusal::ProtectedProcess => "protected-process",
            Refusal::BadSignal => "bad-signal",
        }
    }

    /// The reason a message begins with, if it begins with one.
    pub fn from_message(message: &str) -> Option<Refusal> {
        let code = message.split([':', ' ']).next()?;
        [
            Refusal::OutsideEtc,
            Refusal::BadPath,
            Refusal::IsALink,
            Refusal::NotAFile,
            Refusal::TooLarge,
            Refusal::ProtectedProcess,
            Refusal::BadSignal,
        ]
        .into_iter()
        .find(|r| r.code() == code)
    }
}

/// How a call failed. On every failure the file is as it was and no signal was sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdminError {
    /// Polkit said no, the person cancelled, or the caller is not an administrator.
    NotAuthorized,
    /// The hash on disk is not the one expected; nothing was written.
    Changed,
    Refused(Refusal),
    /// Something else went wrong (the file is as it was).
    Failed,
    /// The helper cannot be reached. Only a client says this.
    Unreachable,
}

impl fmt::Display for AdminError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AdminError::NotAuthorized => f.write_str("not authorised"),
            AdminError::Changed => f.write_str("the file is not what was opened"),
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

/// Reads at most [`MAX_BYTES`] from `reader`; one byte more is [`Refusal::TooLarge`]. Never reads
/// beyond `MAX_BYTES + 1` however much the reader would give.
pub fn read_bounded(reader: &mut dyn std::io::Read) -> Result<Vec<u8>, AdminError> {
    let mut out = Vec::new();
    let mut limited = std::io::Read::take(
        reader,
        u64::try_from(MAX_BYTES)
            .unwrap_or(u64::MAX)
            .saturating_add(1),
    );
    std::io::Read::read_to_end(&mut limited, &mut out).map_err(|_e| AdminError::Failed)?;
    if out.len() > MAX_BYTES {
        return Err(AdminError::Refused(Refusal::TooLarge));
    }
    Ok(out)
}
