//! The shared `Recents` suite on a temporary data directory, and what only the real list has:
//! a file another program wrote, entries whose file is gone, a change by another program.

use std::path::PathBuf;
use std::time::Duration;

use alder_domain::AppId;
use alder_fileops::{Mtime, Path, Recents, RecentsChange, RecentsPolicy, conformance};
use alder_fileops_gio::GioRecents;

fn temp() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("alder-recents-")
        .tempdir()
        .unwrap_or_else(|e| panic!("tempdir: {e}"))
}

#[test]
fn the_adapter_passes_the_shared_suite() {
    let dir = temp();
    let file = dir.path().join("recently-used.xbel");
    let make = || {
        if let Err(_absent) = std::fs::remove_file(&file) {}
        GioRecents::at(file.clone())
    };
    assert_eq!(conformance::recents(make, std::thread::sleep), Ok(()));
}

fn wait_for(
    events: &alder_fileops::RecentsEvents,
    wanted: impl Fn(&RecentsChange) -> bool,
) -> bool {
    for _ in 0..500 {
        if events.drain().iter().any(&wanted) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn entries_whose_file_is_gone_are_listed_as_missing() {
    let dir = temp();
    let mut recents = GioRecents::at(dir.path().join("recently-used.xbel"));
    let there = dir.path().join("there.txt");
    std::fs::write(&there, b"x").unwrap_or_else(|e| panic!("write: {e}"));
    let there = Path::parse(&there.to_string_lossy()).unwrap_or_else(|e| panic!("path: {e}"));
    let gone = Path::parse(&dir.path().join("gone.txt").to_string_lossy())
        .unwrap_or_else(|e| panic!("path: {e}"));
    let app = AppId::new("dev.alderlinux.Files");
    let policy = RecentsPolicy::keep_last(10);
    recents
        .note_opened(&there, &app, Mtime::new(2000), &policy)
        .unwrap_or_else(|e| panic!("{e}"));
    recents
        .note_opened(&gone, &app, Mtime::new(1000), &policy)
        .unwrap_or_else(|e| panic!("{e}"));
    let listed = recents.list(10).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        listed.iter().map(|r| r.present).collect::<Vec<_>>(),
        [true, false]
    );
}

#[test]
fn a_list_written_by_another_program_is_read() {
    let dir = temp();
    let file: PathBuf = dir.path().join("recently-used.xbel");
    // The shape GTK writes: a bookmark with its mime type and the application that opened it.
    std::fs::write(
        &file,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0" xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks" xmlns:mime="http://www.freedesktop.org/standards/shared-mime-info">
  <bookmark href="file:///tmp/from-gtk.txt" added="2026-12-12T08:00:00Z" modified="2026-12-12T08:30:00Z" visited="2026-12-12T08:30:00Z">
    <info>
      <metadata owner="http://freedesktop.org">
        <mime:mime-type type="text/plain"/>
        <bookmark:applications>
          <bookmark:application name="gedit" exec="gedit %u" modified="2026-12-12T08:30:00Z" count="1"/>
        </bookmark:applications>
      </metadata>
    </info>
  </bookmark>
  <bookmark href="https://example.org/not-a-file" added="2026-12-12T08:00:00Z" modified="2026-12-12T08:00:00Z" visited="2026-12-12T08:00:00Z">
    <info><metadata owner="http://freedesktop.org"><mime:mime-type type="text/html"/></metadata></info>
  </bookmark>
</xbel>
"#,
    )
    .unwrap_or_else(|e| panic!("write: {e}"));
    let recents = GioRecents::at(file);
    let listed = recents.list(10).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(listed.len(), 1, "only the file:// entry is listed");
    let first = listed.first().unwrap_or_else(|| panic!("an entry"));
    assert_eq!(first.path.to_string(), "/tmp/from-gtk.txt");
    assert_eq!(first.app.as_str(), "gedit");
    assert!(first.opened.millis() > 0);
}

#[test]
fn another_programs_change_is_announced() {
    let dir = temp();
    let file = dir.path().join("recently-used.xbel");
    let mut mine = GioRecents::at(file.clone());
    let mut theirs = GioRecents::at(file);
    let events = mine.subscribe().unwrap_or_else(|e| panic!("{e}"));
    let path = Path::parse("/tmp/other-program.txt").unwrap_or_else(|e| panic!("path: {e}"));
    theirs
        .note_opened(
            &path,
            &AppId::new("gedit"),
            Mtime::new(9000),
            &RecentsPolicy::keep_last(10),
        )
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(wait_for(&events, |c| *c == RecentsChange::Noted(path.clone())));
    theirs.forget(&path).unwrap_or_else(|e| panic!("{e}"));
    assert!(wait_for(&events, |c| *c == RecentsChange::Forgotten(path.clone())));
}
