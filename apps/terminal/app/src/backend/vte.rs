//! GTK adapter. VTE owns the PTY, input method, selection, resizing and scrollback.

mod marks;
mod scrollback;
pub(crate) use marks::{Ledger, Span};

#[cfg(test)]
mod tests;

use super::{Backend, Direction, Foreground, Launch, Listener, Report, StartError, Style};
use alder_terminal_model::settings::CursorShape;
use libadwaita::gtk::{self, gdk, gio, glib, pango, prelude::*};
use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;
use vte4::{Format, PtyFlags, Regex, Terminal, prelude::*};

pub struct Grid {
    terminal: Terminal,
    started: bool,
    foreground: Foreground,
    host_shell: bool,
    pending: gio::Cancellable,
    query: String,
    history: std::rc::Rc<scrollback::History>,
    pub(crate) ledger: std::rc::Rc<Ledger>,
}

fn rgba(c: alder_tokens::Rgba) -> gdk::RGBA {
    let [r, g, b, a] = [c.r, c.g, c.b, c.a].map(|v| f32::from(v) / f32::from(u8::MAX));
    gdk::RGBA::new(r, g, b, a)
}

fn libc_long(lines: u32) -> std::ffi::c_long {
    std::ffi::c_long::from(lines)
}

// VTE requires PCRE2_MULTILINE in addition to its UTF defaults.
const PCRE2_MULTILINE: u32 = 0x0000_0400;
/// Line height scale matching design tokens (1.15x cell height for 13.5px mono, #1537).
const CELL_HEIGHT_SCALE: f64 = 1.15;

/// Convert authored CSS-pixel size (default `13.5` px) to Pango point units (`10.125` pt at 96 DPI)
/// so Terminal matches Editor's 13px density and still scales with `fonts.scale`.
fn font_size_pango(px: f64) -> i32 {
    (px * (72.0 / 96.0) * f64::from(pango::SCALE)).round() as i32
}

impl Grid {
    pub fn new(style: Style) -> Self {
        let terminal = Terminal::new();
        let history = std::rc::Rc::new(scrollback::History::new(&terminal));
        let mut grid = Self {
            ledger: Ledger::new(&terminal, history.clone()),
            history,
            terminal,
            started: false,
            foreground: Foreground::Unknown,
            host_shell: false,
            pending: gio::Cancellable::new(),
            query: String::new(),
        };
        grid.terminal.search_set_wrap_around(true);
        grid.apply(style);
        grid
    }

    /// Match a whole whitespace-delimited candidate, never the path part of
    /// a URI. VTE owns wrapping, hover underline and OSC 8 cell identity.
    pub(crate) fn path_probe<F: Fn() + 'static>(
        &self,
        clear: F,
    ) -> Result<impl Fn(f64, f64) -> Option<(String, String)> + use<F>, String> {
        let terminal = &self.terminal;
        terminal.set_allow_hyperlink(true);
        let flags = vte4::ffi::VTE_REGEX_FLAGS_DEFAULT.unsigned_abs() | PCRE2_MULTILINE;
        let regex = Regex::for_match(
            r"(?<!\S)(?=[^\s:]*[./])[\p{L}\p{N}._+~/-]++(?::[0-9]{1,10}){0,2}(?!\S)",
            flags,
        )
        .map_err(|e| e.to_string())?;
        let tag = terminal.match_add_regex(&regex, 0);
        terminal.match_set_cursor_name(tag, "pointer");
        terminal.connect_contents_changed(move |_| clear());
        let weak = terminal.downgrade();
        Ok(move |x, y| {
            let term = weak.upgrade()?;
            if !term.is_mapped()
                || !term.allows_hyperlink()
                || term.check_hyperlink_at(x, y).is_some()
            {
                return None;
            }
            let (text, id) = term.check_match_at(x, y);
            if id != tag {
                return None;
            }
            Some((
                text?.into(),
                term.property::<Option<String>>("current-directory-uri")?,
            ))
        })
    }

    /// Replay output only, once the grid has its actual width. No child or PTY.
    #[cfg(feature = "fixture")]
    pub fn replay(&mut self, text: &str, foreground: Foreground) {
        self.foreground = foreground;
        self.started = true;
        self.terminal
            .set_cursor_blink_mode(vte4::CursorBlinkMode::Off);
        let tape = std::cell::Cell::new(Some(text.replace('\n', "\r\n")));
        self.terminal.connect_map(move |terminal| {
            if let Some(text) = tape.take() {
                terminal.feed(text.as_bytes());
            }
        });
    }

    fn listen(&self, notify: Listener) {
        self.ledger.listen(notify.clone());
        let output = notify.clone();
        self.terminal
            .connect_contents_changed(move |_| output(Report::Output));
        let changed = notify.clone();
        let weak = self.terminal.downgrade();
        self.terminal
            .connect_termprop_changed(None, move |term, name| {
                match name {
                    "xterm.title" => changed(Report::Title(
                        term.termprop_string(name).0.unwrap_or_default().into(),
                    )),
                    // vte4 0.10 does not bind ref_termprop_uri. Read the corresponding
                    // GObject property, including a reset, without parsing shell output.
                    "vte.cwd" => {
                        // VTE allows only termprop accessors inside this signal.
                        let weak = weak.clone();
                        let changed = changed.clone();
                        glib::idle_add_local_once(move || {
                            if let Some(term) = weak.upgrade() {
                                changed(Report::DirectoryUri(
                                    term.property("current-directory-uri"),
                                ));
                            }
                        });
                    }
                    _ => (),
                }
            });
        self.terminal.connect_child_exited(move |_, status| {
            notify(Report::Exited(ExitStatus::from_raw(status)));
        });
    }
}

impl Drop for Grid {
    fn drop(&mut self) {
        // Close while spawning: cancel the request as well as releasing VTE's PTY.
        self.pending.cancel();
    }
}

impl Backend for Grid {
    fn spawn(&mut self, launch: Launch, notify: Listener) -> Result<(), StartError> {
        if self.started {
            return Err(StartError::AlreadyStarted);
        }
        launch.validate()?;
        self.host_shell = launch.host_shell;
        self.started = true;
        self.listen(notify.clone());
        let argv: Vec<_> = std::iter::once(launch.program.as_str())
            .chain(launch.args.iter().map(String::as_str))
            .collect();
        let env: Vec<_> = launch
            .environment
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        self.terminal.spawn_async(
            PtyFlags::DEFAULT,
            launch.directory.as_deref(),
            &argv,
            &env.iter().map(String::as_str).collect::<Vec<_>>(),
            glib::SpawnFlags::SEARCH_PATH,
            || {},
            -1,
            Some(&self.pending),
            move |result| {
                if result.is_err() {
                    notify(Report::SpawnFailed);
                }
            },
        );
        Ok(())
    }

    fn foreground(&self) -> Foreground {
        if !self.host_shell {
            // A proxy's PTY tells us nothing about work on the inner TTY.
            // Only childless replay supplies explicit evidence here.
            return self.foreground;
        }
        // VTE starts the shell as the session leader. Sample the PTY itself,
        // not a process table. A matching group cannot establish idleness.
        if let Some(pty) = self.terminal.pty()
            && let Ok(leader) = rustix::termios::tcgetsid(pty.fd())
            && let Ok(group) = rustix::termios::tcgetpgrp(pty.fd())
            && group != leader
        {
            return Foreground::Group(group.as_raw_nonzero());
        }
        Foreground::Unknown
    }

    fn widget(&self) -> Option<gtk::Widget> {
        Some(self.terminal.clone().upcast())
    }

    fn apply(&mut self, style: Style) {
        let mut font = pango::FontDescription::new();
        font.set_family(&style.family);
        // `text.size` is authored in logical pixels (13.5px by default); convert to points
        // (10.125pt at 96 DPI) so Terminal renders at 13.5px instead of 18px and follows `fonts.scale`.
        font.set_size(font_size_pango(style.size));
        self.terminal.set_font(Some(&font));
        self.terminal.set_cell_height_scale(CELL_HEIGHT_SCALE);
        self.terminal.set_cursor_shape(match style.cursor {
            CursorShape::Block => vte4::CursorShape::Block,
            CursorShape::Bar => vte4::CursorShape::Ibeam,
            CursorShape::Underline => vte4::CursorShape::Underline,
        });
        // On stops after `gtk-cursor-blink-timeout` (10 s) without typing, as the RFC says.
        self.terminal.set_cursor_blink_mode(if style.blink {
            vte4::CursorBlinkMode::On
        } else {
            vte4::CursorBlinkMode::Off
        });
        self.terminal
            .set_scrollback_lines(libc_long(style.scrollback));
        let c = style.colours;
        let palette = c.ansi.map(rgba);
        self.terminal.set_colors(
            Some(&rgba(c.foreground)),
            Some(&rgba(c.background)),
            &palette.each_ref(),
        );
        self.terminal.set_color_cursor(Some(&rgba(c.cursor)));
        self.terminal.set_color_highlight(Some(&rgba(c.selection)));
    }

    fn copy(&mut self) {
        self.terminal.copy_clipboard_format(Format::Text);
    }

    fn paste(&mut self) {
        self.terminal.paste_clipboard();
    }

    fn scrollback(&self) -> std::rc::Rc<dyn super::search::Scrollback> {
        self.history.clone()
    }

    fn search(&mut self, query: &str, direction: Direction) -> bool {
        if query.is_empty() || query.contains('\0') {
            self.query.clear();
            self.terminal.search_set_regex(None, 0);
            return false;
        }
        if self.query != query {
            let flags = vte4::ffi::VTE_REGEX_FLAGS_DEFAULT.unsigned_abs() | PCRE2_MULTILINE;
            let Ok(regex) = Regex::for_search(&glib::Regex::escape_string(query), flags) else {
                return false;
            };
            self.terminal.search_set_regex(Some(&regex), 0);
            self.query = query.into();
        }
        match direction {
            Direction::Next => self.terminal.search_find_next(),
            Direction::Previous => self.terminal.search_find_previous(),
        }
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    fn default_size_converts_css_px_to_ten_point_one_pt() {
        let pango_units = font_size_pango(13.5);
        let pt = f64::from(pango_units) / f64::from(pango::SCALE);
        assert!((pt - 10.125).abs() < 0.01, "expected ~10.125pt, got {pt}");
    }
}
