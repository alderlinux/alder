//! GTK adapter. VTE owns the PTY, input method, selection, resizing and scrollback.

#[cfg(test)]
mod tests;

use super::{Backend, Direction, Launch, Listener, Report, StartError, Style};
use libadwaita::gtk::{self, gdk, gio, glib, pango, prelude::*};
use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;
use vte4::{Format, PtyFlags, Regex, Terminal, prelude::*};

pub struct Grid {
    terminal: Terminal,
    started: bool,
    query: String,
}

fn rgba(c: alder_tokens::Rgba) -> gdk::RGBA {
    let [r, g, b, a] = [c.r, c.g, c.b, c.a].map(|v| f32::from(v) / f32::from(u8::MAX));
    gdk::RGBA::new(r, g, b, a)
}

impl Grid {
    pub fn new(style: Style) -> Self {
        let mut grid = Self {
            terminal: Terminal::new(),
            started: false,
            query: String::new(),
        };
        grid.terminal.search_set_wrap_around(true);
        grid.apply(style);
        grid
    }

    fn listen(&self, notify: Listener) {
        let changed = notify.clone();
        self.terminal
            .connect_termprop_changed(None, move |term, name| {
                match name {
                    "xterm.title" => changed(Report::Title(
                        term.termprop_string(name).0.unwrap_or_default().into(),
                    )),
                    // vte4 0.10 does not bind ref_termprop_uri. Read the corresponding
                    // GObject property, including a reset, without parsing shell output.
                    "vte.cwd" => {
                        changed(Report::DirectoryUri(term.property("current-directory-uri")))
                    }
                    _ => (),
                }
            });
        self.terminal.connect_child_exited(move |_, status| {
            notify(Report::Exited(ExitStatus::from_raw(status)));
        });
    }
}

impl Backend for Grid {
    fn spawn(&mut self, launch: Launch, notify: Listener) -> Result<(), StartError> {
        if self.started {
            return Err(StartError::AlreadyStarted);
        }
        launch.validate()?;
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
            None::<&gio::Cancellable>,
            move |result| {
                if result.is_err() {
                    notify(Report::SpawnFailed);
                }
            },
        );
        Ok(())
    }

    fn widget(&self) -> Option<gtk::Widget> {
        Some(self.terminal.clone().upcast())
    }

    fn apply(&mut self, style: Style) {
        let mut font = pango::FontDescription::new();
        font.set_family(&style.family);
        // Terminal RFC: default size in points, independent of the display scale.
        font.set_size(13 * pango::SCALE + pango::SCALE / 2);
        self.terminal.set_font(Some(&font));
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

    fn search(&mut self, query: &str, direction: Direction) -> bool {
        if query.is_empty() || query.contains('\0') {
            self.query.clear();
            self.terminal.search_set_regex(None, 0);
            return false;
        }
        if self.query != query {
            // VTE requires PCRE2_MULTILINE in addition to its UTF defaults.
            const PCRE2_MULTILINE: u32 = 0x0000_0400;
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
