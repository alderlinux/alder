//! The built-in terminal: one libadwaita window per grove with a tab for each
//! session. Each tab is a VTE widget fed by an exec with a terminal over
//! Podman's socket (`Client::exec_tty`), so it needs no host terminal and no
//! host-spawn permission.

use groves_engine::Engine;
use groves_podman::TtySession;
use relm4::adw;
use relm4::adw::prelude::*;
use relm4::gtk;
use relm4::gtk::{gdk, glib, pango};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::rc::Rc;
use std::sync::Arc;
use vte4::prelude::*;

/// What the session's threads tell the tab.
enum Ev {
    /// The exec is running: its input side.
    Ready(Arc<TtySession>, std::os::unix::net::UnixStream),
    /// Output.
    Data(Vec<u8>),
    /// The session ended with this exit code.
    Ended(i64),
    /// It could not start.
    Failed(String),
}

type Sessions = Rc<RefCell<Vec<(adw::TabPage, Rc<RefCell<Option<Arc<TtySession>>>>)>>>;

thread_local! {
    /// The open terminal windows, by grove name.
    static WINDOWS: RefCell<HashMap<String, adw::Window>> = RefCell::new(HashMap::new());
}

fn rgba(hex: &str) -> gdk::RGBA {
    gdk::RGBA::parse(hex).unwrap_or(gdk::RGBA::BLACK)
}

/// Open a terminal on `grove`: a new tab in its window, which is made and
/// shown if it is not open yet.
pub fn open(engine: &Arc<Engine>, grove: &str) {
    let existing = WINDOWS.with(|w| w.borrow().get(grove).cloned());
    if let Some(window) = existing {
        if let Some(view) = tab_view_of(&window) {
            add_tab(engine, grove, &view, &sessions_of(&window));
            window.present();
            return;
        }
    }
    let view = adw::TabView::new();
    let sessions: Sessions = Rc::default();
    let window = adw::Window::builder()
        .title(grove)
        .default_width(900)
        .default_height(560)
        .build();
    window.add_css_class("groves-terminal-window");
    let header = adw::HeaderBar::new();
    let new_tab = gtk::Button::from_icon_name("tab-new-symbolic");
    new_tab.set_tooltip_text(Some("New tab (Ctrl+Shift+T)"));
    header.pack_start(&new_tab);
    let title = adw::WindowTitle::new(grove, "");
    header.set_title_widget(Some(&title));
    let bar = adw::TabBar::builder().view(&view).autohide(true).build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.add_top_bar(&bar);
    toolbar.set_content(Some(&view));
    window.set_content(Some(&toolbar));

    {
        let engine = engine.clone();
        let grove = grove.to_owned();
        let view = view.clone();
        let sessions = sessions.clone();
        new_tab.connect_clicked(move |_| add_tab(&engine, &grove, &view, &sessions));
    }
    {
        let engine = engine.clone();
        let grove = grove.to_owned();
        let view = view.clone();
        let sessions = sessions.clone();
        let keys = gtk::ShortcutController::new();
        keys.set_scope(gtk::ShortcutScope::Local);
        if let Some(trigger) = gtk::ShortcutTrigger::parse_string("<Control><Shift>t") {
            keys.add_shortcut(gtk::Shortcut::new(
                Some(trigger),
                Some(gtk::CallbackAction::new(move |_, _| {
                    add_tab(&engine, &grove, &view, &sessions);
                    glib::Propagation::Stop
                })),
            ));
        }
        window.add_controller(keys);
    }
    // The tab title is the program's own title, prefixed with the grove's name.
    {
        let title = title.clone();
        view.connect_selected_page_notify(move |v| {
            if let Some(p) = v.selected_page() {
                title.set_subtitle(&p.title());
            }
        });
    }
    {
        let sessions = sessions.clone();
        view.connect_close_page(move |v, page| {
            hang_up(&sessions, page);
            v.close_page_finish(page, true);
            glib::Propagation::Stop
        });
    }
    {
        let window = window.clone();
        view.connect_n_pages_notify(move |v| {
            if v.n_pages() == 0 {
                window.close();
            }
        });
    }
    {
        let grove = grove.to_owned();
        let sessions = sessions.clone();
        window.connect_close_request(move |_| {
            for (_, s) in sessions.borrow().iter() {
                if let Some(s) = s.borrow_mut().take() {
                    s.close();
                }
            }
            WINDOWS.with(|w| w.borrow_mut().remove(&grove));
            glib::Propagation::Proceed
        });
    }
    register_parts(&window, &view, &sessions);
    WINDOWS.with(|w| w.borrow_mut().insert(grove.to_owned(), window.clone()));
    add_tab(engine, grove, &view, &sessions);
    window.present();
}

// The window's children are found again through these, not through globals.
thread_local! {
    static PARTS: RefCell<HashMap<adw::Window, (adw::TabView, Sessions)>> = RefCell::new(HashMap::new());
}

fn register_parts(window: &adw::Window, view: &adw::TabView, sessions: &Sessions) {
    PARTS.with(|p| {
        p.borrow_mut()
            .insert(window.clone(), (view.clone(), sessions.clone()));
    });
    let w = window.clone();
    window.connect_destroy(move |_| {
        PARTS.with(|p| p.borrow_mut().remove(&w));
    });
}

fn tab_view_of(window: &adw::Window) -> Option<adw::TabView> {
    PARTS.with(|p| p.borrow().get(window).map(|(v, _)| v.clone()))
}

fn sessions_of(window: &adw::Window) -> Sessions {
    PARTS.with(|p| {
        p.borrow()
            .get(window)
            .map(|(_, s)| s.clone())
            .unwrap_or_default()
    })
}

fn hang_up(sessions: &Sessions, page: &adw::TabPage) {
    let mut all = sessions.borrow_mut();
    if let Some(pos) = all.iter().position(|(p, _)| p == page) {
        let (_, session) = all.remove(pos);
        let taken = session.borrow_mut().take();
        if let Some(s) = taken {
            s.close();
        }
    }
}

fn style(term: &vte4::Terminal) {
    // A 16-colour palette that reads on the dark background (the first eight are
    // the normal colours, the next eight the bright ones).
    const PALETTE: [&str; 16] = [
        "#2b2a28", "#e06c5f", "#7fb26b", "#dcb35c", "#6f9fdc", "#b98ad6", "#5fb8b0", "#d8d3c8",
        "#6b6862", "#f08a7e", "#9ccc88", "#efca7a", "#8fb8ef", "#cfa6e8", "#82d0c8", "#f5f1e8",
    ];
    let palette: Vec<gdk::RGBA> = PALETTE.iter().map(|c| rgba(c)).collect();
    let refs: Vec<&gdk::RGBA> = palette.iter().collect();
    term.set_colors(Some(&rgba("#ece8df")), Some(&rgba("#1b1b1a")), &refs);
    term.set_color_cursor(Some(&rgba("#ece8df")));
    term.set_font(Some(&pango::FontDescription::from_string(
        "JetBrains Mono 11",
    )));
    term.set_scrollback_lines(10_000);
    term.set_audible_bell(false);
    term.set_allow_hyperlink(true);
    term.set_scroll_on_keystroke(true);
    term.set_cursor_blink_mode(vte4::CursorBlinkMode::Off);
}

fn add_tab(engine: &Arc<Engine>, grove: &str, view: &adw::TabView, sessions: &Sessions) {
    let term = vte4::Terminal::new();
    style(&term);
    term.set_hexpand(true);
    term.set_vexpand(true);
    let scroll = gtk::ScrolledWindow::builder().child(&term).build();
    let page = view.append(&scroll);
    page.set_title(grove);
    view.set_selected_page(&page);
    term.grab_focus();

    // Copy and paste, as in other terminals.
    {
        let t = term.clone();
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, state| {
            let mods = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK;
            if state.contains(mods) {
                match key {
                    gdk::Key::C | gdk::Key::c => {
                        t.copy_clipboard_format(vte4::Format::Text);
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::V | gdk::Key::v => {
                        t.paste_clipboard();
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
            }
            glib::Propagation::Proceed
        });
        term.add_controller(keys);
    }
    {
        let page = page.clone();
        let grove = grove.to_owned();
        term.connect_window_title_changed(move |t| {
            let title = t.window_title().map(|s| s.to_string()).unwrap_or_default();
            page.set_title(&if title.is_empty() {
                grove.clone()
            } else {
                format!("{grove}: {title}")
            });
        });
    }

    let slot: Rc<RefCell<Option<Arc<TtySession>>>> = Rc::default();
    sessions.borrow_mut().push((page.clone(), slot.clone()));

    let (tx, rx) = relm4::channel::<Ev>();
    let (cols, rows) = size_of(&term);
    {
        let engine = engine.clone();
        let grove = grove.to_owned();
        std::thread::spawn(move || pump(&engine, &grove, cols, rows, &tx));
    }
    let term2 = term.clone();
    let page2 = page.clone();
    let view2 = view.clone();
    relm4::spawn_local(async move {
        let mut input: Option<std::os::unix::net::UnixStream> = None;
        while let Some(ev) = rx.recv().await {
            match ev {
                Ev::Ready(session, writer) => {
                    *slot.borrow_mut() = Some(session.clone());
                    input = Some(writer.try_clone().unwrap_or(writer));
                    let w = input.as_ref().and_then(|w| w.try_clone().ok());
                    let w = RefCell::new(w);
                    term2.connect_commit(move |_, text, _| {
                        if let Some(w) = w.borrow_mut().as_mut() {
                            if w.write_all(text.as_bytes()).is_err() {
                                // The session is over; the reader reports it.
                            }
                        }
                    });
                    watch_size(&term2, session);
                    // Development aid: GROVES_TYPE is typed into every new tab (through the
                    // same path as the keyboard) after a second, for screenshots.
                    if let Ok(text) = std::env::var("GROVES_TYPE") {
                        let t = term2.clone();
                        glib::timeout_add_local_once(
                            std::time::Duration::from_secs(1),
                            move || {
                                t.feed_child(format!("{text}\n").as_bytes());
                            },
                        );
                    }
                }
                Ev::Data(bytes) => term2.feed(&bytes),
                Ev::Ended(code) => {
                    slot.borrow_mut().take();
                    if code == 0 {
                        view2.close_page(&page2);
                    } else {
                        term2.feed(
                            format!("\r\n[the process ended with exit code {code}]\r\n").as_bytes(),
                        );
                    }
                    break;
                }
                Ev::Failed(why) => {
                    term2.feed(format!("Could not open a terminal: {why}\r\n").as_bytes());
                    break;
                }
            }
        }
        drop(input);
    });
}

fn size_of(term: &vte4::Terminal) -> (u16, u16) {
    let cols = u16::try_from(term.column_count()).unwrap_or(80).max(1);
    let rows = u16::try_from(term.row_count()).unwrap_or(24).max(1);
    (cols, rows)
}

/// Tell the container's terminal when the widget's size changes.
fn watch_size(term: &vte4::Terminal, session: Arc<TtySession>) {
    let last = Rc::new(RefCell::new(size_of(term)));
    let term = term.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
        if term.root().is_none() {
            return glib::ControlFlow::Break;
        }
        let now = size_of(&term);
        if now != *last.borrow() {
            *last.borrow_mut() = now;
            let s = session.clone();
            // The resize is a short request; do it off the main thread.
            std::thread::spawn(move || {
                if s.resize(now.0, now.1).is_err() {
                    // The session ended meanwhile.
                }
            });
        }
        glib::ControlFlow::Continue
    });
}

/// Off the main thread: start the exec and copy its output until it ends.
fn pump(engine: &Engine, grove: &str, cols: u16, rows: u16, tx: &relm4::Sender<Ev>) {
    let mut spec = engine.enter_spec(grove, None);
    spec.env
        .retain(|e| !e.starts_with("TERM=") && !e.starts_with("COLORTERM="));
    spec.env.push("TERM=xterm-256color".into());
    spec.env.push("COLORTERM=truecolor".into());
    let session = match engine.client.exec_tty(grove, &spec, cols, rows) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            tx.emit(Ev::Failed(e.to_string()));
            return;
        }
    };
    let (Ok(mut reader), Ok(writer)) = (session.reader(), session.writer()) else {
        tx.emit(Ev::Failed("could not use the connection".into()));
        return;
    };
    tx.emit(Ev::Ready(session.clone(), writer));
    let mut buf = vec![0u8; 32 * 1024];
    while let Ok(n) = reader.read(&mut buf) {
        match buf.get(..n).filter(|c| !c.is_empty()) {
            Some(chunk) => tx.emit(Ev::Data(chunk.to_vec())),
            None => break,
        }
    }
    tx.emit(Ev::Ended(session.exit_code().unwrap_or(0)));
}
