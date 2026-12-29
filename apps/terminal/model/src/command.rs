//! #758: a command a host program asked for (`alder-terminal -- COMMAND…`, `-e`), as
//! `xdg-terminal-exec` and a `Terminal=true` desktop entry give it. It is an argument
//! vector, never shell text: nothing here joins, splits, quotes or expands it. The
//! command line adds no authority the caller did not have, so it is the caller's own
//! program on the host, and is never offered by the palette or kept after the tab.
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

/// Why an argument vector cannot be run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandError {
    /// Nothing after `--` or `-e`.
    Missing,
    /// The first word, the program, is empty.
    NoProgram,
    /// An argument or the directory holds a NUL byte, which no process can receive.
    Nul,
    /// The caller's directory is not an absolute path.
    Directory,
}

/// A program and its arguments, exactly as given, the directory it was asked from, and
/// any safe forwarded environment variables (#758, #1190).
#[derive(Clone, PartialEq, Eq)]
pub struct HostCommand {
    program: String,
    args: Vec<String>,
    directory: Option<PathBuf>,
    environment: Vec<(String, String)>,
}

impl std::fmt::Debug for HostCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print forwarded environment variable values.
        let env_keys: Vec<&str> = self.environment.iter().map(|(k, _)| k.as_str()).collect();
        f.debug_struct("HostCommand")
            .field("program", &self.program)
            .field("args", &self.args)
            .field("directory", &self.directory)
            .field("environment_keys", &env_keys)
            .finish()
    }
}

impl HostCommand {
    /// Validate the words after `--` or `-e`. The first is the program; its lookup in
    /// `PATH` belongs to the backend, as with any other program started from a shell.
    pub fn new(argv: Vec<String>, directory: Option<PathBuf>) -> Result<Self, CommandError> {
        Self::with_environment(argv, directory, Vec::new())
    }

    /// Validate the words after `--` or `-e` and attach caller environment entries filtered
    /// through [`crate::env_forward::filter`].
    pub fn with_environment(
        argv: Vec<String>,
        directory: Option<PathBuf>,
        environment: Vec<(String, String)>,
    ) -> Result<Self, CommandError> {
        let mut words = argv.into_iter();
        let program = words.next().ok_or(CommandError::Missing)?;
        if program.is_empty() {
            return Err(CommandError::NoProgram);
        }
        let args: Vec<String> = words.collect();
        if program.contains('\0') || args.iter().any(|word| word.contains('\0')) {
            return Err(CommandError::Nul);
        }
        if let Some(directory) = &directory
            && (!directory.is_absolute() || directory.to_string_lossy().contains('\0'))
        {
            return Err(CommandError::Directory);
        }
        Ok(Self {
            program,
            args,
            directory,
            environment: crate::env_forward::filter(environment),
        })
    }

    /// The first word, as given.
    pub fn program(&self) -> &str {
        &self.program
    }

    /// Every word after the program, as given.
    pub fn args(&self) -> &[String] {
        &self.args
    }

    /// Where the caller asked from, so a relative path means what it meant to them.
    pub fn directory(&self) -> Option<&Path> {
        self.directory.as_deref()
    }

    /// Safe caller environment variables to overlay on top of the session environment (#1190).
    pub fn environment(&self) -> &[(String, String)] {
        &self.environment
    }

    /// The tab's title until the program sets one: the program's file name.
    pub fn name(&self) -> &str {
        Path::new(&self.program)
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or(&self.program)
    }
}

/// How a command's child ended, or that it never began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// It ended with this status.
    Code(i32),
    /// A signal ended it.
    Signal(i32),
    /// No child was started: the program was not found or not runnable.
    NotStarted,
}

impl Exit {
    /// The words a tab shows after the title.
    pub fn label(self) -> String {
        match self {
            Self::Code(code) => format!("exited {code}"),
            Self::Signal(signal) => format!("killed by signal {signal}"),
            Self::NotStarted => "could not start".into(),
        }
    }
}

/// A session started from the command line: it stays after its child ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Run {
    pub(super) exit: Option<Exit>,
}
