//! The adjustment is relative to the ring, but both cursor_position and
//! text_range_format use absolute rows. Never assume the cursor is at the bottom.
use crate::backend::search::{Error, MAX_ROWS, Scrollback};
use libadwaita::gtk::{gio, glib::Unichar, prelude::*};
use std::{cell::Cell, io, ops::Range, rc::Rc};
use vte4::{Format, Terminal, WriteFlags, prelude::*};

pub(super) struct History {
    terminal: Terminal,
    revision: Rc<Cell<u64>>,
}

impl History {
    pub fn new(terminal: &Terminal) -> Self {
        let revision = Rc::new(Cell::new(0u64));
        let counter = revision.clone();
        terminal.connect_contents_changed(move |_| counter.set(counter.get().wrapping_add(1)));
        Self {
            terminal: terminal.clone(),
            revision,
        }
    }

    fn origin(&self, count: i64) -> Result<i64, Error> {
        let cursor = self.terminal.cursor_position().1;
        let low = cursor.saturating_add(1).saturating_sub(count).max(0);
        let high = cursor
            .saturating_add(self.terminal.row_count())
            .saturating_sub(count)
            .max(0);
        if low == high || self.row(low)? != "\n" {
            return Ok(low);
        }
        // Out-of-ring rows export as blank lines too. VTE's whole-buffer
        // writer starts exactly at the ring head. Count just its leading LFs,
        // stopping at the first text byte; never copy the buffer into memory.
        let stream = gio::WriteOutputStream::new(Prefix::default());
        let result =
            self.terminal
                .write_contents_sync(&stream, WriteFlags::Default, gio::Cancellable::NONE);
        let Ok(prefix) = stream.close_and_take().downcast::<Prefix>() else {
            return Err(Error::Unavailable);
        };
        if !prefix.found {
            return if result.is_ok() {
                Ok(low)
            } else {
                Err(Error::Unavailable)
            };
        }
        for origin in low..=high {
            if self.row(origin.saturating_add(prefix.lines))? != "\n" {
                return Ok(origin);
            }
        }
        Err(Error::Unavailable)
    }
}

#[derive(Default)]
struct Prefix {
    lines: i64,
    found: bool,
}

impl io::Write for Prefix {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        for &byte in bytes {
            if byte != b'\n' {
                self.found = true;
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            self.lines = self.lines.saturating_add(1);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Scrollback for History {
    fn rows(&self) -> Result<Range<i64>, Error> {
        let adjustment = self.terminal.vadjustment().ok_or(Error::Unavailable)?;
        let count = adjustment.upper() as i64;
        if count > MAX_ROWS || self.terminal.column_count() > 4096 {
            return Err(Error::Limit);
        }
        let start = self.origin(count)?;
        Ok(start..start.saturating_add(count))
    }

    fn row(&self, row: i64) -> Result<String, Error> {
        self.terminal
            .text_range_format(Format::Text, row, 0, row.saturating_add(1), 0)
            .0
            .map(String::from)
            .ok_or(Error::Unavailable)
    }

    fn revision(&self) -> u64 {
        self.revision.get()
    }

    fn cell_size(&self) -> (i64, i64) {
        (self.terminal.char_width(), self.terminal.char_height())
    }

    fn columns(&self, row: i64, bytes: Range<usize>) -> Option<Range<i64>> {
        // A prefix ending inside a wide glyph already includes all its bytes;
        // combining marks are exported with the base cell, tabs as one byte.
        let terminal = &self.terminal;
        let columns = terminal.column_count();
        let len = |col| terminal.text_range_format(Format::Text, row, 0, row, col).1;
        let locate = |offset| {
            let (mut low, mut high) = (0i64, columns);
            while low < high {
                let mid = low.midpoint(high);
                if len(mid.saturating_add(1)) <= offset {
                    low = mid.saturating_add(1);
                } else {
                    high = mid;
                }
            }
            low
        };
        let start = locate(bytes.start);
        let last = locate(bytes.end.checked_sub(1)?);
        let next = locate(len(last.checked_add(1)?));
        let end = if next < columns {
            next
        } else {
            let cell = terminal
                .text_range_format(Format::Text, row, last, row, last.checked_add(1)?)
                .0?;
            let c = cell.chars().next()?;
            let wide = c.is_wide() || (terminal.cjk_ambiguous_width() == 2 && c.is_wide_cjk());
            last.checked_add(if wide { 2 } else { 1 })?
        };
        (start < end && end <= columns).then_some(start..end)
    }
}
