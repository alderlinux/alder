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

/// One validated link found in a VTE viewport together with its probe coordinate for revalidation.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LocatedLink {
    pub(crate) link: alder_terminal_model::links::WebLink,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

/// VTE-native hyperlink (OSC 8) and plain web URL probe bound to one terminal grid.
#[derive(Clone)]
pub(crate) struct LinkProbe {
    terminal: glib::WeakRef<Terminal>,
    tag: i32,
}

const MAX_VISIBLE_LINKS: usize = 64;

impl LinkProbe {
    /// Inspect the cell at widget coordinate `(x, y)`.
    /// OSC 8 always takes precedence over plain-URL matching so spoofed display text
    /// cannot override or bypass an OSC 8 target.
    pub(crate) fn at(&self, x: f64, y: f64) -> Option<alder_terminal_model::links::WebLink> {
        let term = self.terminal.upgrade()?;
        if !term.is_mapped() || !term.allows_hyperlink() {
            return None;
        }
        if let Some(uri) = term.check_hyperlink_at(x, y) {
            return alder_terminal_model::links::recognise_osc8(&uri);
        }
        let (text, id) = term.check_match_at(x, y);
        if id != self.tag {
            return None;
        }
        alder_terminal_model::links::recognise_plain(&text?)
    }

    /// Scan the currently visible cells for validated web links in reading order,
    /// deduplicating repeated cells of the same link while preserving a concrete
    /// coordinate for activation-time revalidation.
    pub(crate) fn visible(&self) -> Vec<LocatedLink> {
        let Some(term) = self.terminal.upgrade() else {
            return Vec::new();
        };
        if !term.is_mapped() || !term.allows_hyperlink() {
            return Vec::new();
        }
        let cw = term.char_width().max(1) as f64;
        let ch = term.char_height().max(1) as f64;
        let width = f64::from(term.width());
        let height = f64::from(term.height());
        let mut found: Vec<LocatedLink> = Vec::new();
        let mut y = ch * 0.5;
        while y < height && found.len() < MAX_VISIBLE_LINKS {
            let mut x = cw * 0.5;
            while x < width && found.len() < MAX_VISIBLE_LINKS {
                if let Some(link) = self.at(x, y)
                    && !found.iter().any(|existing| existing.link == link)
                {
                    found.push(LocatedLink { link, x, y });
                }
                x += cw;
            }
            y += ch;
        }
        found
    }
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

/// Build the VTE `PangoFontDescription` for `family`, `size_px` and `text.ligatures`.
///
/// Pango 1.56+ parses `#features` in `FontDescription::from_string`, so disabling OpenType
/// ligatures (`liga`, `calt`, `dlig`) works without extra FFI bindings and propagates through
/// VTE's `pango_font_description_copy` / `merge` into HarfBuzz shaping.
fn font_description(family: &str, size_px: f64, ligatures: bool) -> pango::FontDescription {
    let mut font = if ligatures {
        pango::FontDescription::new()
    } else {
        pango::FontDescription::from_string("#liga=0,calt=0,dlig=0")
    };
    font.set_family(family);
    font.set_size(font_size_pango(size_px));
    font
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

    /// Match VTE-native OSC 8 hyperlinks and plain `http`/`https` URLs without
    /// depending on file recognition or OSC 7 working directories (#1010).
    ///
    /// OSC 8 cells always take precedence over plain-URL regexes: if an OSC 8 cell
    /// carries an unsupported or malformed destination (e.g. `file://` or `javascript:`),
    /// it fails closed and never falls through to matching spoofed display text.
    pub(crate) fn link_probe<F: Fn() + 'static>(&self, clear: F) -> Result<LinkProbe, String> {
        let terminal = &self.terminal;
        terminal.set_allow_hyperlink(true);
        let flags = vte4::ffi::VTE_REGEX_FLAGS_DEFAULT.unsigned_abs() | PCRE2_MULTILINE;
        let regex = Regex::for_match(
            r#"(?i)(?<![\p{L}\p{N}_.:/-])https?://[^\s<>"'`\x00-\x1f\x7f]+"#,
            flags,
        )
        .map_err(|e| e.to_string())?;
        let tag = terminal.match_add_regex(&regex, 0);
        terminal.match_set_cursor_name(tag, "pointer");
        terminal.connect_contents_changed(move |_| clear());
        Ok(LinkProbe {
            terminal: terminal.downgrade(),
            tag,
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
        let spawn_flags = if launch.environment.iter().any(|(k, _)| k == "PATH") {
            glib::SpawnFlags::SEARCH_PATH_FROM_ENVP
        } else {
            glib::SpawnFlags::SEARCH_PATH
        };
        self.terminal.spawn_async(
            PtyFlags::DEFAULT,
            launch.directory.as_deref(),
            &argv,
            &env.iter().map(String::as_str).collect::<Vec<_>>(),
            spawn_flags,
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
        // `text.size` is authored in logical pixels (13.5px by default); convert to points
        // (10.125pt at 96 DPI) so Terminal renders at 13.5px instead of 18px and follows `fonts.scale`.
        let font = font_description(&style.family, style.size, style.ligatures);
        self.terminal.set_font(Some(&font));
        if style.ligatures {
            self.terminal.remove_css_class("no-ligatures");
        } else {
            self.terminal.add_css_class("no-ligatures");
        }
        self.ledger.set_marks(style.marks);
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

    #[test]
    fn ligatures_toggle_updates_pango_font_features() {
        let enabled = font_description("monospace", 13.5, true);
        assert_eq!(enabled.family().as_deref(), Some("monospace"));
        assert_eq!(enabled.size(), font_size_pango(13.5));
        assert!(
            !enabled.to_str().contains("liga=0"),
            "enabled ligatures should not disable liga: {}",
            enabled.to_str()
        );

        let disabled = font_description("monospace", 13.5, false);
        assert_eq!(disabled.family().as_deref(), Some("monospace"));
        assert_eq!(disabled.size(), font_size_pango(13.5));
        let rendered = disabled.to_str();
        assert!(
            rendered.contains("liga=0")
                && rendered.contains("calt=0")
                && rendered.contains("dlig=0"),
            "disabled ligatures must carry OpenType feature overrides: {rendered}"
        );
    }

    #[test]
    fn style_with_settings_propagates_ligatures_and_marks() {
        let tokens = alder_tokens::Tokens::load().unwrap();
        let mut settings = alder_terminal_model::settings::Settings {
            ligatures: false,
            marks: false,
            ..alder_terminal_model::settings::Settings::default()
        };
        let style = Style::from_tokens(&tokens, false)
            .unwrap()
            .with_settings(&settings);
        assert!(!style.ligatures);
        assert!(!style.marks);

        settings.ligatures = true;
        settings.marks = true;
        let style = Style::from_tokens(&tokens, false)
            .unwrap()
            .with_settings(&settings);
        assert!(style.ligatures);
        assert!(style.marks);
    }
}
