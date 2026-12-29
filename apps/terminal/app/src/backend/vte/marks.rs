//! VTE groups changes, not instructions: only the last status survives and
//! property order is unspecified. Read ephemeral values during the signal,
//! but sample the grid only *after* it returns, as VTE requires.
use super::scrollback::History;
use crate::backend::{Listener, Report, search::Scrollback};
use alder_terminal_model::blocks::{Block, Mark, Status};
use libadwaita::gtk::{glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    hash::{BuildHasher, RandomState},
    ops::Range,
    rc::Rc,
    time::Instant,
};
use vte4::{Format, Terminal, prelude::*};

#[derive(Default, Clone, Copy)]
struct Batch {
    prompt: bool,
    start: bool,
    end: Option<Option<Status>>,
}

#[derive(Clone, Copy)]
struct Prompt {
    row: i64,
    column: i64,
    prefix: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    pub rows: Range<i64>,
    pub block: Block,
    pub copy: bool,
    fingerprint: u64,
}

#[derive(Default)]
struct Observations {
    size: (i64, i64),
    prompt: Option<Prompt>,
    awaiting: Option<i64>,
    start: Option<(Prompt, u64)>,
    pending: Option<Range<i64>>,
    blocks: VecDeque<Span>,
}

/// Only row coordinates and ephemeral fingerprints, never a history of text.
pub(crate) struct Ledger {
    terminal: Terminal,
    history: Rc<History>,
    key: RandomState,
    state: RefCell<Observations>,
    marks: Cell<bool>,
    refresh: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Ledger {
    pub(super) fn new(terminal: &Terminal, history: Rc<History>) -> Rc<Self> {
        let ledger = Rc::new(Self {
            terminal: terminal.clone(),
            history,
            key: RandomState::new(),
            state: RefCell::default(),
            marks: Cell::new(true),
            refresh: RefCell::default(),
        });
        let weak = Rc::downgrade(&ledger);
        terminal.connect_contents_changed(move |_| {
            if let Some(ledger) = weak.upgrade() {
                ledger.geometry();
                ledger.finish_prompt();
                ledger.changed();
            }
        });
        if let Some(adjustment) = terminal.vadjustment() {
            let weak = Rc::downgrade(&ledger);
            adjustment.connect_value_changed(move |_| {
                if let Some(ledger) = weak.upgrade() {
                    ledger.changed();
                }
            });
            let weak = Rc::downgrade(&ledger);
            adjustment.connect_changed(move |_| {
                if let Some(ledger) = weak.upgrade() {
                    ledger.changed();
                }
            });
        }
        ledger
    }

    pub(crate) fn on_change(&self, queue: impl Fn() + 'static) {
        self.refresh.replace(Some(Rc::new(queue)));
    }

    pub(crate) fn marks_enabled(&self) -> bool {
        self.marks.get()
    }

    pub(crate) fn set_marks(&self, enabled: bool) {
        if self.marks.replace(enabled) != enabled {
            self.changed();
        }
    }

    fn changed(&self) {
        let queue = self.refresh.borrow().clone();
        if let Some(queue) = queue {
            queue();
        }
    }

    pub(super) fn listen(self: &Rc<Self>, notify: Listener) {
        let clock = Instant::now();
        let current = Rc::new(RefCell::new(Rc::new(Cell::new(Batch::default()))));
        let capture = current.clone();
        let weak = Rc::downgrade(self);
        // vte4 exposes the detailed signal, not its enclosing batch. Observe
        // the boundary without dereferencing the native property-ID array.
        self.terminal
            .connect_local("termprops-changed", false, move |_| {
                let stamp = clock.elapsed();
                let batch = Rc::new(Cell::new(Batch::default()));
                capture.replace(batch.clone());
                let latest = capture.clone();
                let weak = weak.clone();
                let notify = notify.clone();
                glib::idle_add_local_full(glib::Priority::HIGH, move || {
                    let props = batch.get();
                    if (props.prompt || props.start || props.end.is_some())
                        && let Some(ledger) = weak.upgrade()
                    {
                        let current = Rc::ptr_eq(&batch, &latest.borrow());
                        let mark = ledger.observe(props, stamp, current);
                        notify(Report::Mark(mark));
                    }
                    glib::ControlFlow::Break
                });
                Some(false.to_value())
            });
        self.terminal
            .connect_termprop_changed(None, move |terminal, name| {
                let cell = current.borrow();
                let mut batch = cell.get();
                match name {
                    "vte.shell.precmd" => batch.prompt = true,
                    "vte.shell.preexec" => batch.start = true,
                    "vte.shell.postexec" => {
                        batch.end = Some(
                            terminal
                                .termprop_uint(name)
                                .and_then(|v| u8::try_from(v).ok())
                                .map(Status),
                        )
                    }
                    _ => return,
                }
                cell.set(batch);
            });
    }

    fn geometry(&self) {
        let size = (self.terminal.column_count(), self.terminal.row_count());
        let mut state = self.state.borrow_mut();
        if size != state.size {
            *state = Observations {
                size,
                ..Observations::default()
            };
        }
    }

    // precmd can arrive before the prompt text, on a still-blank row.
    // Only accept the next prefix if it is on that exact marked row.
    fn finish_prompt(&self) {
        let mut state = self.state.borrow_mut();
        if let Some(row) = state.awaiting {
            let (column, y) = self.terminal.cursor_position();
            if y != row {
                state.awaiting = None;
            } else if column > 0 {
                state.awaiting = None;
                state.prompt = self.prefix(row, column).map(|prefix| Prompt {
                    row,
                    column,
                    prefix,
                });
            }
        }
    }

    fn prefix(&self, row: i64, column: i64) -> Option<u64> {
        let text = self
            .terminal
            .text_range_format(Format::Text, row, 0, row, column)
            .0?;
        (!text.is_empty()).then(|| self.key.hash_one(text.as_bytes()))
    }

    fn observe(&self, batch: Batch, at: std::time::Duration, current: bool) -> Mark {
        self.geometry();
        let mut state = self.state.borrow_mut();
        state.pending = None;
        state.awaiting = None;
        let (x, y) = self.terminal.cursor_position();
        let old = state
            .prompt
            .take()
            .filter(|p| current && p.row < y && self.prefix(p.row, p.column) == Some(p.prefix));
        let start = state.start.take();
        if batch.prompt && current && x > 0 {
            state.prompt = self.prefix(y, x).map(|prefix| Prompt {
                row: y,
                column: x,
                prefix,
            });
        }
        if batch.prompt && current && x == 0 && self.history.row(y).is_ok_and(|s| s == "\n") {
            state.awaiting = Some(y);
        }
        // A command may finish without a final newline. In that case the
        // next prompt shares its last output row: excluding the prompt would
        // truncate the copy. Require an empty boundary or the original prefix.
        let boundary = |p: Prompt| {
            state.awaiting.is_some()
                || state
                    .prompt
                    .is_some_and(|next| next.column == p.column && p.prefix == next.prefix)
        };
        match (batch.start, batch.end, batch.prompt) {
            (false, None, true) => Mark::Prompt,
            (true, None, false) => {
                // Output may already have advanced the cursor. Do not infer
                // the start from a rendered prompt or from a later line.
                if let Some(p) = old
                    && y == p.row.saturating_add(1)
                    && x == 0
                    && self.history.row(y).is_ok_and(|s| s == "\n")
                    && let Ok(line) = self.history.row(p.row)
                    && line.ends_with('\n')
                {
                    state.start = Some((p, self.key.hash_one(line)));
                }
                Mark::Start(at)
            }
            (true, Some(Some(status)), true) => {
                if let Some(p) = old
                    && p.row.saturating_add(1) == y
                    && boundary(p)
                    && start.is_none()
                {
                    state.pending = Some(p.row..y);
                    Mark::Coalesced(status)
                } else {
                    Mark::Prompt
                }
            }
            (false, Some(status), prompt) => {
                if let Some((p, hash)) = start
                    && boundary(p)
                    && p.row < y
                    && self
                        .history
                        .row(p.row)
                        .is_ok_and(|s| self.key.hash_one(s) == hash)
                {
                    state.pending = Some(p.row..y);
                }
                Mark::End { at, status, prompt }
            }
            _ => Mark::Lost,
        }
    }

    fn text(&self, rows: &Range<i64>) -> Option<glib::GString> {
        if rows.is_empty()
            || rows.end.saturating_sub(rows.start) > 256
            || self.terminal.column_count() > 4096
        {
            return None;
        }
        let text = self
            .terminal
            .text_range_format(Format::Text, rows.start, 0, rows.end, 0)
            .0?;
        text.ends_with('\n').then_some(text)
    }

    pub(crate) fn complete(&self, block: Block) {
        let Some(rows) = self.state.borrow_mut().pending.take() else {
            return;
        };
        self.record(rows, block);
    }

    fn record(&self, rows: Range<i64>, block: Block) {
        if block.status.is_none() {
            return;
        }
        let Some(text) = self.text(&rows) else { return };
        let mut state = self.state.borrow_mut();
        // Bound total validation work as well as the size of one block.
        state
            .blocks
            .retain(|b| b.rows.end <= rows.start && b.rows.start >= rows.end.saturating_sub(512));
        if state.blocks.len() >= 256 {
            state.blocks.pop_front();
        }
        // Never include a soft-wrapped command continuation in the output,
        // including when a fixture is replayed in a narrow pane.
        let copy = rows.end > rows.start.saturating_add(1)
            && self.primary_history()
            && self
                .history
                .row(rows.start)
                .is_ok_and(|row| row.ends_with('\n'));
        state.blocks.push_back(Span {
            rows,
            block,
            copy,
            fingerprint: self.key.hash_one(text.as_bytes()),
        });
        self.changed();
    }

    // VTE has no public alternate-screen bit. Positive retained scrollback
    // excludes the alternate screen; without that evidence don't offer copy.
    fn primary_history(&self) -> bool {
        self.terminal
            .vadjustment()
            .is_some_and(|a| a.upper() > a.page_size())
    }

    fn valid(&self, span: &Span, rows: &Range<i64>) -> bool {
        rows.start <= span.rows.start
            && span.rows.end <= rows.end
            && self
                .text(&span.rows)
                .is_some_and(|text| self.key.hash_one(text.as_bytes()) == span.fingerprint)
    }

    pub(crate) fn spans(&self) -> Option<(i64, Vec<Span>)> {
        self.geometry();
        let mut state = self.state.borrow_mut();
        if state.blocks.is_empty() {
            return None;
        }
        let rows = self.history.rows().ok()?;
        let primary = self.primary_history();
        state
            .blocks
            .retain(|span| (!span.copy || primary) && self.valid(span, &rows));
        Some((rows.start, state.blocks.iter().cloned().collect()))
    }

    pub(crate) fn output(&self, span: &Span) -> Option<glib::GString> {
        self.geometry();
        if !span.copy
            || !self.primary_history()
            || !self.state.borrow().blocks.contains(span)
            || !self.valid(span, &self.history.rows().ok()?)
        {
            return None;
        }
        let first_output = span.rows.start.checked_add(1)?;
        self.text(&(span.rows.start..first_output))?;
        self.text(&(first_output..span.rows.end))
    }
}

#[cfg(feature = "fixture")]
impl Ledger {
    /// Replay boundaries on the immutable tape on reflow as well. The
    /// compositor may resize the mapped window after the initial frame.
    pub(crate) fn replay(self: &Rc<Self>, blocks: Vec<(usize, Block)>) {
        let weak = Rc::downgrade(self);
        self.terminal.connect_contents_changed(move |terminal| {
            let Some(ledger) = weak.upgrade() else { return };
            ledger.geometry();
            if !ledger.state.borrow().blocks.is_empty() {
                return;
            }
            let end = terminal.cursor_position().1;
            let mut lines = (0..end).filter(|row| {
                ledger
                    .history
                    .row(*row)
                    .is_ok_and(|text| text.ends_with('\n'))
            });
            let mut first = 0;
            let mut ranges = Vec::new();
            for &(count, block) in &blocks {
                let Some(last) = lines.nth(count.saturating_sub(1)) else {
                    return;
                };
                let next = last.saturating_add(1);
                ranges.push((first..next, block));
                first = next;
            }
            if first == end {
                for (rows, block) in ranges {
                    ledger.record(rows, block);
                }
            }
        });
    }
}

/// Run with the ordinary disposable VTE test, before attaching its PTY.
#[cfg(test)]
pub(super) fn check_ranges(ledger: &Ledger) {
    use std::time::Duration;
    let term = &ledger.terminal;
    let feed = |data: &str| {
        let before = ledger.history.revision();
        term.feed(data.as_bytes());
        super::tests::until("block range", || ledger.history.revision() != before);
    };
    let observe = |batch| ledger.observe(batch, Duration::ZERO, true);
    let prompt = Batch {
        prompt: true,
        ..Batch::default()
    };
    let start = Batch {
        start: true,
        ..Batch::default()
    };
    let end = Batch {
        end: Some(Some(Status(0))),
        ..prompt
    };
    let block = Block {
        status: Some(Status(0)),
        elapsed: None,
        notification: None,
    };
    term.set_scrollback_lines(64);
    for change in [
        "\x1b[1A\rchanged",
        "\x1b[?1049h",
        &"more\r\n".repeat(100),
        "\x1bc",
    ] {
        term.reset(true, true);
        feed(&"old\r\n".repeat(30));
        feed("$ ");
        observe(prompt);
        feed("one\r\ncoalesced\r\n$ ");
        assert_eq!(observe(Batch { start: true, ..end }), Mark::Prompt);
        feed("two\r\n");
        observe(start);
        feed("partial\r\nlast$ ");
        observe(end);
        ledger.complete(block);
        assert!(ledger.spans().is_none());
        feed("\r\n$ ");
        observe(prompt);
        feed("three\r\n");
        observe(start);
        feed("output\r\n$ ");
        observe(end);
        ledger.complete(block);
        let (_, spans) = ledger.spans().unwrap();
        assert_eq!(spans.len(), 1);
        assert!(
            ledger
                .output(&spans[0])
                .is_some_and(|text| text == "output\n")
        );
        feed(change);
        assert!(ledger.output(&spans[0]).is_none());
        assert!(
            ledger
                .spans()
                .is_none_or(|(_, remaining)| remaining.is_empty())
        );
        if change == "\x1b[?1049h" {
            feed("\x1b[?1049l");
        }
    }
    term.reset(true, true);
    term.set_scrollback_lines(512);
}
