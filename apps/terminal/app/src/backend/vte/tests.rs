//! Run with ALDER_TEST_VTE=1 in a disposable Wayland session with SHELL=/bin/bash.
//! This test takes over the session's clipboard. Ordinary CI uses the display-free tape.
//! With ALDER_TEST_VTE_KEYS=1, type aé then Return after the clipboard round trip.
use super::*;
use alder_tokens::Tokens;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub(super) fn until(message: &str, ready: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "timeout: {message}");
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn live_shell_on_disposable_display() {
    if std::env::var("ALDER_TEST_VTE").as_deref() != Ok("1") {
        return;
    }
    gtk::init().unwrap();
    let tokens = Tokens::load().unwrap();
    let mut grid = Grid::new(Style::from_tokens(&tokens, false).unwrap());
    let window = gtk::Window::new();
    window.set_default_size(720, 400);
    window.set_child(grid.widget().as_ref());
    window.present();
    grid.terminal.grab_focus();
    until("mapped", || grid.terminal.is_mapped());
    until("allocation", || {
        grid.terminal.width() > 0 && grid.terminal.height() > 0
    });
    let settled = Instant::now();
    until("stable", || settled.elapsed() >= Duration::from_millis(250));
    live_search(&grid, &window);
    super::marks::check_ranges(&grid.ledger);

    let mut launch = Launch::shell();
    launch.directory = Some("/tmp".into());
    launch
        .environment
        .push(("ALDER_TEST_WORD".into(), "[alder]".into()));
    launch.args = vec![
        "-c".into(),
        r#"
        test "$PWD" = /tmp || exit 1
        set -m
        /bin/bash -c 'printf "\033]0;group ready\007"; read -r line' || exit 4
        printf '%s\n' "$ALDER_TEST_WORD"
        seq 1 100
        printf '\033]0;ready\007\033]7;file:///tmp\007'
        read -r -N 7 line
        test "$line" = "$ALDER_TEST_WORD" || exit 2
        if test "$ALDER_TEST_VTE_KEYS" = 1; then
            printf '\033]0;type now\007'
            read -r line
            test "$line" = 'aé' || exit 3
        fi
        exit 7
    "#
        .into(),
    ];
    let reports = Rc::new(RefCell::new(Vec::new()));
    let sink = reports.clone();
    grid.spawn(launch, Rc::new(move |event| sink.borrow_mut().push(event)))
        .unwrap();
    until("foreground job", || {
        reports
            .borrow()
            .contains(&Report::Title("group ready".into()))
    });
    assert!(matches!(grid.foreground(), Foreground::Group(_)));
    grid.terminal.feed_child(b"\n");
    until("title", || {
        reports.borrow().contains(&Report::Title("ready".into()))
    });
    // The shell is executing a builtin read in its own group, not known idle.
    assert_eq!(grid.foreground(), Foreground::Unknown);
    until("directory", || {
        reports
            .borrow()
            .contains(&Report::DirectoryUri(Some("file:///tmp".into())))
    });
    assert!(
        !reports
            .borrow()
            .iter()
            .any(|report| matches!(report, Report::Mark(_)))
    );
    let columns = grid.terminal.column_count();
    window.set_default_size(480, 320);
    until("resize", || grid.terminal.column_count() < columns);
    grid.apply(Style::from_tokens(&tokens, true).unwrap());
    assert!(grid.search("[alder]", Direction::Previous));
    assert_eq!(
        grid.terminal.text_selected(Format::Text).as_deref(),
        Some("[alder]")
    );
    grid.copy();
    grid.paste();
    if std::env::var("ALDER_TEST_VTE_KEYS").as_deref() == Ok("1") {
        until("keyboard prompt", || {
            reports.borrow().contains(&Report::Title("type now".into()))
        });
        window.set_title(Some("type now"));
    }
    until("exit", || {
        reports
            .borrow()
            .iter()
            .any(|e| matches!(e, Report::Exited(_)))
    });
    let code = reports.borrow().iter().find_map(|event| match event {
        Report::Exited(status) => status.code(),
        _ => None,
    });
    assert_eq!(code, Some(7));
    window.close();
}

/// #758: the words reach the child as an argument vector, with no shell between.
#[test]
fn live_command_on_disposable_display() {
    if std::env::var("ALDER_TEST_VTE").as_deref() != Ok("1") {
        return;
    }
    gtk::init().unwrap();
    let tokens = Tokens::load().unwrap();
    let mut grid = Grid::new(Style::from_tokens(&tokens, false).unwrap());
    let window = gtk::Window::new();
    window.set_default_size(720, 400);
    window.set_child(grid.widget().as_ref());
    window.present();
    until("mapped", || grid.terminal.is_mapped());
    let command = alder_terminal_model::HostCommand::new(
        [
            "printf", "<%s>\\n", "$HOME", "a b;id", "*", "$(id)", "`id`", "",
        ]
        .map(String::from)
        .into(),
        Some("/tmp".into()),
    )
    .unwrap();
    let reports = Rc::new(RefCell::new(Vec::new()));
    let sink = reports.clone();
    grid.spawn(
        Launch::command(&command),
        Rc::new(move |event| sink.borrow_mut().push(event)),
    )
    .unwrap();
    until("exit", || {
        reports
            .borrow()
            .iter()
            .any(|e| matches!(e, Report::Exited(_)))
    });
    let code = reports.borrow().iter().find_map(|event| match event {
        Report::Exited(status) => status.code(),
        _ => None,
    });
    assert_eq!(code, Some(0));
    until("output", || {
        grid.terminal
            .text_format(Format::Text)
            .is_some_and(|text| text.contains("<>"))
    });
    let text = grid.terminal.text_format(Format::Text).unwrap();
    let shown: Vec<&str> = text.lines().filter(|l| l.starts_with('<')).collect();
    assert_eq!(
        shown,
        ["<$HOME>", "<a b;id>", "<*>", "<$(id)>", "<`id`>", "<>"]
    );
    window.close();

    // A program that is not there is a failed start, reported, not a shell's "not found".
    let mut missing = Grid::new(Style::from_tokens(&tokens, false).unwrap());
    let command =
        alder_terminal_model::HostCommand::new(vec!["alder-no-such-program".into()], None).unwrap();
    let reports = Rc::new(RefCell::new(Vec::new()));
    let sink = reports.clone();
    missing
        .spawn(
            Launch::command(&command),
            Rc::new(move |event| sink.borrow_mut().push(event)),
        )
        .unwrap();
    until("spawn failure", || {
        reports.borrow().contains(&Report::SpawnFailed)
    });

    // #1190: forwarded caller PATH resolves programs in the caller's PATH and delivers safe
    // variables while keeping denied loader/shell variables out of the child environment.
    let bin_dir = std::env::temp_dir().join(format!("alder-term-env-test-{}", std::process::id()));
    std::fs::create_dir_all(&bin_dir).unwrap();
    let script = bin_dir.join("alder-env-probe");
    std::fs::write(
        &script,
        "#!/bin/sh\nprintf 'FOO=%s\\nLD=%s\\n' \"$FOO\" \"$LD_PRELOAD\"\n",
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let forwarded_path = format!(
        "{}:{}",
        bin_dir.display(),
        std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into())
    );
    let command = alder_terminal_model::HostCommand::with_environment(
        vec!["alder-env-probe".into()],
        Some("/tmp".into()),
        vec![
            ("FOO".into(), "alder-1190-ok".into()),
            ("PATH".into(), forwarded_path),
            ("LD_PRELOAD".into(), "/tmp/must-not-forward.so".into()),
        ],
    )
    .unwrap();
    let mut env_grid = Grid::new(Style::from_tokens(&tokens, false).unwrap());
    let env_window = gtk::Window::new();
    env_window.set_default_size(720, 400);
    env_window.set_child(env_grid.widget().as_ref());
    env_window.present();
    until("env mapped", || env_grid.terminal.is_mapped());
    let reports = Rc::new(RefCell::new(Vec::new()));
    let sink = reports.clone();
    env_grid
        .spawn(
            Launch::command(&command),
            Rc::new(move |event| sink.borrow_mut().push(event)),
        )
        .unwrap();
    until("env exit", || {
        reports
            .borrow()
            .iter()
            .any(|e| matches!(e, Report::Exited(_)))
    });
    let code = reports.borrow().iter().find_map(|event| match event {
        Report::Exited(status) => status.code(),
        _ => None,
    });
    assert_eq!(code, Some(0));
    until("env output", || {
        env_grid
            .terminal
            .text_format(Format::Text)
            .is_some_and(|text| text.contains("FOO=alder-1190-ok"))
    });
    let out = env_grid.terminal.text_format(Format::Text).unwrap();
    assert!(out.contains("FOO=alder-1190-ok"), "output: {out}");
    assert!(
        out.contains("LD=\n") || out.contains("LD=\r\n"),
        "output: {out}"
    );
    assert!(!out.contains("must-not-forward"), "output: {out}");
    env_window.close();
    let _ = std::fs::remove_dir_all(&bin_dir);
}

fn live_search(grid: &Grid, window: &gtk::Window) {
    use crate::backend::search::{Query, find};
    let source = grid.scrollback();
    let search = |text: &str| {
        glib::MainContext::default()
            .block_on(find(
                source.as_ref(),
                Query {
                    text: text.into(),
                    case: true,
                    regex: false,
                },
            ))
            .unwrap()
    };
    let term = &grid.terminal;
    let cols = term.column_count();
    let rows = term.row_count();
    let retained = rows + 12;
    term.set_scrollback_lines(retained);
    // Include leading blank lines at the head of a nonzero ring. Move the
    // cursor up after writing to rule out deriving the base from its row.
    let mut output = "old\r\n".repeat(100);
    output.push_str("\r\n\r\n");
    output.push_str("a界be\u{301}C\tend\r\n");
    output.push_str(&"a".repeat(usize::try_from(cols).unwrap() - 2));
    output.push_str("xyZW\r\nxy\r\nZW\r\n");
    output.push_str(&"plain\r\n".repeat(usize::try_from(retained).unwrap() - 8));
    output.push_str("last\x1b[3A");
    let before = source.revision();
    term.feed(output.as_bytes());
    until("history", || source.revision() != before);
    assert!(
        term.cursor_position().1 > 100,
        "rows {rows} cols {cols} cursor {:?}",
        term.cursor_position()
    );
    let matches = search("xyZW");
    assert_eq!(matches.rows, 100..100 + retained);
    assert_eq!(matches.hits.len(), 1);
    assert_eq!(matches.selected_row(), Some(103));
    assert_eq!(matches.hits[0].len(), 2);
    assert_eq!(matches.hits[0][1].bytes, 0..2);
    assert_eq!(source.columns(102, 1..4), Some(1..3));
    assert_eq!(source.columns(102, 6..8), Some(4..5));
    assert_eq!(source.columns(102, 10..13), Some(8..11));
    assert_eq!(search("old").hits.len(), 0);
    assert_eq!(search("last").hits.len(), 1);
    window.set_default_size(430, 320);
    until("rewrap", || term.column_count() < cols);
    assert_eq!(search("xyZW").hits.len(), 1);
    let before = source.revision();
    term.feed(b"updated");
    until("updated", || source.revision() != before);
    assert_eq!(search("updated").hits.len(), 1);
    term.reset(true, true);
    term.set_scrollback_lines(512);
    window.set_default_size(720, 400);
    until("restore", || term.column_count() == cols);
}

/// In a private Wayland session only. Type false, then `sleep .3; seq 1 65`,
/// then `sleep 2`. No shell input is supplied by this test or by Terminal.
#[test]
fn live_profile_blocks_on_disposable_display() {
    if std::env::var("ALDER_TEST_BLOCKS").as_deref() != Ok("1") {
        return;
    }
    use alder_terminal_model::{
        Command, Event, State, Target,
        blocks::{Mark, Status},
        step,
    };
    gtk::init().unwrap();
    let mut grid = Grid::new(Style::from_tokens(&Tokens::load().unwrap(), false).unwrap());
    let window = gtk::Window::new();
    window.set_default_size(720, 400);
    window.set_child(grid.widget().as_ref());
    window.set_title(Some("Profile test"));
    window.present();
    grid.terminal.grab_focus();
    let (state, Command::Start(id, _)) = step(State::default(), Event::NewTab(Target::Host)) else {
        panic!()
    };
    let state = RefCell::new(state);
    let ledger = grid.ledger.clone();
    let observed = Rc::new(RefCell::new(Vec::new()));
    let record = observed.clone();
    let mut launch = Launch::shell();
    launch.args = vec![
        "--noprofile".into(),
        "--rcfile".into(),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../image/rootfs/etc/profile.d/zz-alder-prompt.sh"
        )
        .into(),
        "-i".into(),
    ];
    launch
        .environment
        .push(("HISTFILE".into(), "/dev/null".into()));
    grid.spawn(
        launch,
        Rc::new(move |report| {
            if let Report::Mark(mark) = report {
                let (next, command) = step(state.take(), Event::Mark(id, mark));
                state.replace(next);
                if let Command::Completed(_, block) = command {
                    ledger.complete(block);
                }
                record.borrow_mut().push(mark);
            }
        }),
    )
    .unwrap();
    until("first prompt", || observed.borrow().contains(&Mark::Prompt));
    until("three commands", || {
        observed
            .borrow()
            .iter()
            .filter(|m| matches!(m, Mark::End { .. } | Mark::Coalesced(_)))
            .count()
            >= 3
    });
    let (_, spans) = grid.ledger.spans().unwrap();
    assert_eq!(spans.len(), 3, "marks: {:?}", observed.borrow());
    assert_eq!(spans[0].block.status, Some(Status(1)));
    assert!(!spans[0].copy);
    let output = grid.ledger.output(&spans[1]).unwrap();
    assert!(output.lines().eq((1..=65).map(|n| n.to_string())));
    assert!(spans[2].block.time_label().is_some());
    let cols = grid.terminal.column_count();
    window.set_default_size(450, 320);
    until("rewrap", || grid.terminal.column_count() < cols);
    assert!(grid.ledger.spans().is_none());
    assert!(grid.ledger.output(&spans[1]).is_none());
    window.close();
}

/// In an isolated Wayland session. With ALDER_TEST_PATH_CLICK also set,
/// Ctrl+click the first token after its tooltip appears. Never starts an app.
#[test]
fn live_paths_on_disposable_display() {
    if std::env::var("ALDER_TEST_PATHS").as_deref() != Ok("1") {
        return;
    }
    use alder_apps::{
        door::{Door, FileAt, Position},
        open::{FakeLauncher, Launch},
    };
    use groves_core::{kernel::GroveName, location::Place};
    gtk::init().unwrap();
    let tokens = Tokens::load().unwrap();
    let grid = Grid::new(Style::from_tokens(&tokens, false).unwrap());
    let window = gtk::Window::new();
    window.set_default_size(720, 400);
    let layer = gtk::Overlay::new();
    let term = &grid.terminal;
    layer.set_child(Some(term));
    window.set_child(Some(&layer));
    let launcher = FakeLauncher::new();
    let sink = launcher.clone();
    let place = Place::Grove(GroveName::parse("work").unwrap());
    let hit = crate::paths::connect(
        &grid,
        term.upcast_ref(),
        place,
        true,
        &tokens,
        Some(Rc::new(move |handoff| assert!(handoff.deliver(&sink)))),
    )
    .unwrap();
    window.present();
    until("mapped", || term.width() > 0 && term.is_mapped());
    let settled = Instant::now();
    until("stable", || settled.elapsed() >= Duration::from_millis(250));
    let columns = usize::try_from(term.column_count()).unwrap();
    let output = format!(
        "\x1b]7;file://work/home/test/Groves/work/alder\x07src/preview.rs:112:21\r\n\
         https://example.invalid/src/x.rs:9\r\n\
         \x1b]8;;https://example.invalid\x07src/x.rs:9\x1b]8;;\x07\r\n\
         https://example.invalid/{}src/x.rs:9\r\n\
         bad.rs:12:3:4\r\n",
        "a".repeat(columns - "https://example.invalid/".len())
    );
    term.feed(output.as_bytes());
    until("diagnostic", || term.cursor_position().1 >= 6);
    let x = term.char_width() as f64;
    let y = term.char_height() as f64;
    assert!(hit(x, y / 2.0).unwrap().path().ends_with("src/preview.rs"));
    assert!(hit(x * 30.0, y * 1.5).is_none());
    assert!(term.check_hyperlink_at(x, y * 2.5).is_some());
    assert!(hit(x, y * 2.5).is_none());
    assert!(hit(x, y * 4.5).is_none(), "wrapped URI suffix");
    assert!(hit(x, y * 5.5).is_none(), "malformed diagnostic");
    assert!(launcher.launched().is_empty());
    if std::env::var("ALDER_TEST_PATH_CLICK").as_deref() == Ok("1") {
        window.set_title(Some("Ready for Ctrl+click"));
        until("Ctrl+click", || !launcher.launched().is_empty());
        assert_eq!(
            launcher.launched(),
            [Launch::Door(Door::Editor(vec![FileAt {
                path: "/home/test/Groves/work/alder/src/preview.rs".into(),
                at: Position::new(112, Some(21)),
            }]))]
        );
    }
    term.feed(b"\x1b]7;file://remote.invalid/home/test/Groves/work/alder\x07");
    until("remote directory invalidates the target", || {
        hit(x, y / 2.0).is_none()
    });
    window.close();
}

/// Disposable VTE verification for #1010: plain URLs, OSC 8 (including spoofed display text),
/// wrapped URLs, unsupported schemes, and keyboard discovery — completely independent of
/// `paths::connect` and OSC 7 working directories. Never launches an external browser.
#[test]
fn live_links_on_disposable_display() {
    if std::env::var("ALDER_TEST_VTE").as_deref() != Ok("1")
        && std::env::var("ALDER_TEST_LINKS").as_deref() != Ok("1")
    {
        return;
    }
    use alder_apps::open::{FakeLauncher, Launch};
    use alder_terminal_model::links::LinkKind;

    gtk::init().unwrap();
    let tokens = Tokens::load().unwrap();
    let grid = Grid::new(Style::from_tokens(&tokens, false).unwrap());
    let window = gtk::Window::new();
    window.set_default_size(720, 400);
    let layer = gtk::Overlay::new();
    let term = &grid.terminal;
    layer.set_child(Some(term));
    window.set_child(Some(&layer));

    let launcher = FakeLauncher::new();
    let sink = launcher.clone();
    // Notice: NO `paths::install` and NO OSC 7 directory!
    let pane_links = crate::links::connect(
        &grid,
        term.upcast_ref(),
        true,
        &tokens,
        Some(Rc::new(move |handoff| assert!(handoff.deliver(&sink)))),
    )
    .unwrap();
    window.present();
    until("mapped", || term.width() > 0 && term.is_mapped());
    let settled = Instant::now();
    until("stable", || settled.elapsed() >= Duration::from_millis(250));

    let columns = usize::try_from(term.column_count()).unwrap();
    let wrapped_tail = format!("{}end", "a".repeat(columns.saturating_sub(12)));
    let wrapped_url = format!("https://wrapped.example/{wrapped_tail}");
    let output = format!(
        "Visit (https://plain.example/docs).\r\n\
         \x1b]8;;https://actual.example/dest\x07https://spoofed.example/safe\x1b]8;;\x07\r\n\
         \x1b]8;;file:///etc/passwd\x07https://spoofed-file.example/\x1b]8;;\x07\r\n\
         \x1b]8;;javascript:alert(1)\x07click-js\x1b]8;;\x07\r\n\
         {wrapped_url}\r\n"
    );
    term.feed(output.as_bytes());
    until("links output", || term.cursor_position().1 >= 6);

    let x = term.char_width() as f64;
    let y = term.char_height() as f64;

    // Row 0: plain URL with surrounding punctuation trimmed.
    let plain = pane_links
        .probe(x * 10.0, y * 0.5)
        .expect("plain URL matched");
    assert_eq!(plain.kind(), LinkKind::PlainUrl);
    assert_eq!(plain.as_str(), "https://plain.example/docs");

    // Row 1: spoofed OSC 8 hyperlink resolves to ACTUAL destination, never displayed text.
    let osc8 = pane_links
        .probe(x * 2.0, y * 1.5)
        .expect("OSC 8 link matched");
    assert_eq!(osc8.kind(), LinkKind::Osc8);
    assert_eq!(osc8.as_str(), "https://actual.example/dest");
    assert!(osc8.display_text_differs(Some("https://spoofed.example/safe")));

    // Row 2: OSC 8 with `file://` target whose display text is an https URL MUST fail closed.
    assert!(pane_links.probe(x * 2.0, y * 2.5).is_none());

    // Row 3: OSC 8 with `javascript:` scheme MUST fail closed.
    assert!(pane_links.probe(x * 2.0, y * 3.5).is_none());

    // Row 4 + wrapped Row 5: wrapped plain URL matches full URL from both rows.
    let wrapped_row_1 = pane_links
        .probe(x * 2.0, y * 4.5)
        .expect("wrapped URL first row");
    let wrapped_row_2 = pane_links
        .probe(x * 2.0, y * 5.5)
        .expect("wrapped URL continuation row");
    assert_eq!(wrapped_row_1.as_str(), wrapped_url);
    assert_eq!(wrapped_row_2.as_str(), wrapped_url);

    // Keyboard visible scan discovers all 3 valid links and zero unsupported links.
    let visible = pane_links.visible();
    let urls: Vec<&str> = visible.iter().map(|loc| loc.link.as_str()).collect();
    assert_eq!(
        urls,
        [
            "https://plain.example/docs",
            "https://actual.example/dest",
            wrapped_url.as_str(),
        ]
    );
    assert!(launcher.launched().is_empty());

    // Keyboard chooser session activates OSC 8 target with revalidation and FakeLauncher.
    let scan_links = pane_links.clone();
    let hit_links = pane_links.clone();
    let sink = launcher.clone();
    let session = crate::links::ChooserSession::open(
        &(Rc::new(move || scan_links.visible()) as crate::links::Scan),
        Rc::new(move |px, py| hit_links.probe(px, py)),
        Rc::new(|| Some(alder_terminal_model::fixtures::browser_apps())),
        Rc::new(move |handoff| assert!(handoff.deliver(&sink))),
    )
    .expect("chooser ready");
    assert_eq!(session.activate(1), crate::links::ChooserOutcome::Delivered);
    assert_eq!(launcher.launched(), [Launch::OpenUrl(osc8.url().clone())]);

    // Clear terminal -> stale target fails closed.
    term.reset(true, true);
    assert_eq!(session.activate(1), crate::links::ChooserOutcome::Stale);
    assert_eq!(launcher.launched().len(), 1);
    window.close();
}

/// Real-VTE key check against `dev.alderlinux.Terminal.commands.json`: mounts a real
/// `vte4::Terminal` with the capture-phase `Commands::controller` and verifies every
/// command chord and shell control key through GTK's key-pressed signal.
#[test]
fn live_command_table_keys_on_disposable_display() {
    if std::env::var("ALDER_TEST_VTE").as_deref() != Ok("1") {
        return;
    }
    use crate::commands::{Commands, gdk_presses_for_chord};
    use crate::search::Action;
    use alder_command::CommandTable;
    use alder_terminal_model::{Event, MenuKey};
    use std::cell::Cell;

    gtk::init().unwrap();
    let tokens = Tokens::load().unwrap();
    let grid = Grid::new(Style::from_tokens(&tokens, false).unwrap());
    let window = gtk::Window::new();
    window.set_default_size(720, 400);
    window.set_child(grid.widget().as_ref());

    let search_open = Rc::new(Cell::new(false));
    let dispatched = Rc::new(RefCell::new(Vec::<String>::new()));
    let commands = Commands::new().unwrap();
    let search_flag = search_open.clone();
    let hit_search = dispatched.clone();
    let hit_links = dispatched.clone();
    let hit_event = dispatched.clone();
    let hit_clip = dispatched.clone();
    let controller = commands.controller(
        |key| match key {
            MenuKey::Number(n) => Some(Event::ChooseGrove(
                groves_core::kernel::GroveName::parse(&format!("grove-{n}")).unwrap(),
            )),
            _ => None,
        },
        move |action| {
            if action == Action::Open || search_flag.get() {
                hit_search.borrow_mut().push(format!("search:{action:?}"));
                true
            } else {
                false
            }
        },
        move || {
            hit_links.borrow_mut().push("links".into());
            true
        },
        move |event| {
            hit_event.borrow_mut().push(format!("event:{event:?}"));
            true
        },
        move |clip| {
            hit_clip.borrow_mut().push(format!("clip:{clip:?}"));
            true
        },
    );
    window.add_controller(controller.clone());
    window.present();
    grid.terminal.grab_focus();
    until("mapped", || grid.terminal.is_mapped());

    let shipped = CommandTable::from_json(include_str!(
        "../../../../data/dev.alderlinux.Terminal.commands.json"
    ))
    .unwrap();
    for cmd in shipped.commands() {
        let Some(chord) = cmd.chord() else { continue };
        let is_search = cmd.context().as_str() == alder_terminal_model::commands::SEARCH;
        for (key, mods) in gdk_presses_for_chord(&chord.to_string()) {
            dispatched.borrow_mut().clear();
            search_open.set(false);
            let stopped = controller.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &mods]);
            if is_search {
                assert!(!stopped, "search chord {chord} intercepted while closed");
                assert!(dispatched.borrow().is_empty());
                search_open.set(true);
                let stopped = controller.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &mods]);
                assert!(stopped, "search chord {chord} missed while open");
                assert_eq!(dispatched.borrow().len(), 1);
            } else {
                assert!(stopped, "app chord {chord} not intercepted on real VTE");
                assert_eq!(dispatched.borrow().len(), 1);
            }
        }
    }
    search_open.set(false);
    for (key, mods) in [
        (gdk::Key::c, gdk::ModifierType::CONTROL_MASK),
        (gdk::Key::d, gdk::ModifierType::CONTROL_MASK),
        (gdk::Key::z, gdk::ModifierType::CONTROL_MASK),
        (gdk::Key::r, gdk::ModifierType::CONTROL_MASK),
        (gdk::Key::t, gdk::ModifierType::CONTROL_MASK),
        (gdk::Key::f, gdk::ModifierType::ALT_MASK),
    ] {
        dispatched.borrow_mut().clear();
        let stopped = controller.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &mods]);
        assert!(!stopped, "shell key {key:?} ({mods:?}) stolen from VTE");
        assert!(dispatched.borrow().is_empty());
    }
    window.close();
}
