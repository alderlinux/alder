//! One session per pane. The caller supplies the command and routes reports by pane id.
//! The grid, not the window model, owns the scrollback and clipboard interaction.

pub mod scripted;
pub mod search;
pub mod vte;

use alder_terminal_model::Foreground;
use alder_terminal_model::settings::{CursorShape, Settings};
use alder_tokens::{TerminalColours, Tokens};
use libadwaita::gtk;
use std::process::ExitStatus;
use std::rc::Rc;

/// An argv, not shell text. Environment entries supplement the inherited environment.
/// Never log these fields or the grid contents.
pub struct Launch {
    host_shell: bool,
    pub program: String,
    pub args: Vec<String>,
    pub environment: Vec<(String, String)>,
    pub directory: Option<String>,
}

impl Launch {
    /// The host shell only. Choosing between host and grove belongs to the caller.
    pub fn shell() -> Self {
        Self {
            host_shell: true,
            program: std::env::var("SHELL")
                .ok()
                .filter(|path| std::path::Path::new(path).is_absolute())
                .unwrap_or_else(|| "/bin/sh".into()),
            args: Vec::new(),
            environment: Vec::new(),
            directory: None,
        }
    }

    /// The validated name is a single argv element, never shell text.
    pub fn enter(name: &groves_core::kernel::GroveName) -> Self {
        Self {
            host_shell: false,
            program: "groves".into(),
            args: vec!["enter".into(), name.as_str().into()],
            environment: Vec::new(),
            directory: None,
        }
    }

    /// The caller's own argument vector on the host (#758), word for word: the program is
    /// looked up in `PATH` by the backend, and nothing joins, splits or expands a word.
    /// Any safe forwarded caller environment (#1190) overlays the session environment.
    pub fn command(command: &alder_terminal_model::HostCommand) -> Self {
        Self {
            host_shell: false,
            program: command.program().into(),
            args: command.args().to_vec(),
            environment: command.environment().to_vec(),
            directory: command
                .directory()
                .and_then(|directory| directory.to_str())
                .map(Into::into),
        }
    }

    fn validate(&self) -> Result<(), StartError> {
        if self.program.is_empty()
            || self.program.contains('\0')
            || self.args.iter().any(|s| s.contains('\0'))
            || self.directory.as_ref().is_some_and(|s| s.contains('\0'))
            || self
                .environment
                .iter()
                .any(|(k, v)| k.is_empty() || k.contains(['=', '\0']) || v.contains('\0'))
        {
            return Err(StartError::InvalidCommand);
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum StartError {
    InvalidCommand,
    AlreadyStarted,
}

/// A directory is reported as a URI. Do not treat a remote OSC 7 as a local path.
#[derive(Debug, PartialEq, Eq)]
pub enum Report {
    /// An atomic batch of shell properties, stamped by the backend.
    Mark(alder_terminal_model::blocks::Mark),
    Output,
    Title(String),
    DirectoryUri(Option<String>),
    Exited(ExitStatus),
    SpawnFailed,
}

pub type Listener = Rc<dyn Fn(Report)>;

#[derive(Clone)]
pub struct Style {
    pub family: String,
    pub colours: TerminalColours,
    /// Points.
    pub size: f64,
    pub ligatures: bool,
    pub cursor: CursorShape,
    pub blink: bool,
    pub marks: bool,
    pub scrollback: u32,
}

impl Style {
    pub fn from_tokens(tokens: &Tokens, dark: bool) -> Result<Self, String> {
        Ok(Self {
            family: tokens.font("mono").ok_or("missing mono font")?.into(),
            colours: tokens.terminal_colours(dark)?,
            size: 13.5,
            ligatures: true,
            cursor: CursorShape::Block,
            blink: false,
            marks: true,
            scrollback: 10_000,
        })
    }

    /// The person's `apps/terminal.toml`: the family when they named one, the size, ligatures,
    /// the cursor, command marks and the scrollback. The colours are the tokens', chosen by
    /// `colours.theme`.
    pub fn with_settings(mut self, settings: &Settings) -> Self {
        if !settings.font.is_empty() {
            self.family = settings.font.clone();
        }
        self.size = settings.size;
        self.ligatures = settings.ligatures;
        self.cursor = settings.cursor;
        self.blink = settings.blink;
        self.marks = settings.marks;
        self.scrollback = settings.scrollback;
        self
    }
}

#[derive(Clone, Copy)]
pub enum Direction {
    Next,
    Previous,
}

pub trait Backend {
    /// Start once. Asynchronous failure is delivered to the listener.
    fn spawn(&mut self, launch: Launch, notify: Listener) -> Result<(), StartError>;
    /// Fresh evidence for a close request or its answer, never inferred from output.
    fn foreground(&self) -> Foreground;
    /// A display-free replay has no widget.
    fn widget(&self) -> Option<gtk::Widget>;
    fn apply(&mut self, style: Style);
    fn copy(&mut self);
    fn paste(&mut self);
    /// Literal scrollback search. An empty query clears the search.
    fn search(&mut self, query: &str, direction: Direction) -> bool;
    /// A read-only search surface. The backend retains ownership of all cells.
    fn scrollback(&self) -> Rc<dyn search::Scrollback>;
}
