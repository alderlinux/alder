//! Run with ALDER_TEST_VTE=1 in a disposable Wayland session with SHELL=/bin/bash.
//! This test takes over the session's clipboard. Ordinary CI uses the display-free tape.
//! With ALDER_TEST_VTE_KEYS=1, type aé then Return after the clipboard round trip.
use super::*;
use alder_tokens::Tokens;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn until(message: &str, ready: impl Fn() -> bool) {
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

    let mut launch = Launch::shell();
    launch.directory = Some("/tmp".into());
    launch
        .environment
        .push(("ALDER_TEST_WORD".into(), "[alder]".into()));
    launch.args = vec![
        "-c".into(),
        r#"
        test "$PWD" = /tmp || exit 1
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
    until("title", || {
        reports.borrow().contains(&Report::Title("ready".into()))
    });
    assert!(
        reports
            .borrow()
            .contains(&Report::DirectoryUri(Some("file:///tmp".into())))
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
