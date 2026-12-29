//! Follow `~/.config/alder/apps/terminal.toml` and hand each good reading to the window.
//!
//! The store keeps the last good values when the file breaks (CF2), so a reading here is always
//! complete. A problem is logged as its key and position and never its value: the file may hold
//! a path or a name the log must not carry.
use alder_config::{Diagnostic, Severity, Update};
use alder_config_gio::{Followed, Store};
use alder_terminal_model::settings::{SCHEMA, Settings};

/// The area now, and a follower that calls `apply` with every new reading until it is dropped.
pub fn follow(store: &Store, apply: impl Fn(Settings) + 'static) -> (Settings, Followed) {
    let followed = store.follow(&SCHEMA, move |update: Update| {
        report(&update.diagnostics);
        if !update.changed.is_empty() {
            apply(Settings::from_config(&update.config));
        }
    });
    let (config, diagnostics) = alder_config::ConfigStore::get(store, &SCHEMA);
    report(&diagnostics);
    (Settings::from_config(&config), followed)
}

fn report(diagnostics: &[Diagnostic]) {
    for d in diagnostics {
        if d.severity() == Severity::Error {
            tracing::warn!(
                key = d.key.as_deref().unwrap_or(""),
                line = d.line,
                column = d.column,
                "terminal.toml: a value is refused; the last good one stays"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_terminal_model::settings::{CursorShape, Theme};
    use std::{cell::RefCell, path::Path, rc::Rc, time::Duration};

    fn store(root: &Path) -> Store {
        Store::at(root.join("user"), root.join("admin"), root.join("image"))
            .with_runtime(root.join("run"))
    }

    fn write(root: &Path, text: &str) {
        let file = root.join("user/apps/terminal.toml");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    fn pump(seen: &Rc<RefCell<Vec<Settings>>>, until: impl Fn(&[Settings]) -> bool) {
        let context = glib::MainContext::ref_thread_default();
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < end && !until(&seen.borrow()) {
            context.iteration(false);
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    use libadwaita::glib;

    /// Acceptance: the file changes the open tabs; a mistake keeps the last good values; mending
    /// it changes them again. Real files, a real store, isolated directories.
    #[test]
    fn editing_the_file_reaches_the_window_and_a_mistake_changes_nothing() {
        glib::MainContext::new()
            .with_thread_default(edited)
            .unwrap();
    }

    fn edited() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "[text]\nsize = 15\n");
        let seen: Rc<RefCell<Vec<Settings>>> = Rc::default();
        let sink = seen.clone();
        let (first, _followed) = follow(&store(dir.path()), move |s| sink.borrow_mut().push(s));
        assert_eq!(first.size, 15.0);

        write(dir.path(), "[text]\nsize = 18\n[cursor]\nshape = \"bar\"\n");
        pump(&seen, |s| !s.is_empty());
        let now = seen.borrow().last().cloned().unwrap();
        assert_eq!((now.size, now.cursor), (18.0, CursorShape::Bar));

        // A line that does not parse, and a value out of range: nothing is applied.
        let before = seen.borrow().len();
        write(dir.path(), "[text\nsize = =\n");
        pump(&seen, |s| s.len() > before);
        write(
            dir.path(),
            "[text]\nsize = 18\n[cursor]\nshape = \"star\"\n",
        );
        pump(&seen, |s| s.len() > before);
        let last = seen.borrow().last().cloned().unwrap();
        assert_eq!(last.size, 18.0, "the broken file did not change the size");
        assert_eq!(last.theme, Theme::Desk);
        assert_eq!(
            last.cursor,
            CursorShape::Bar,
            "a refused shape is not applied"
        );

        write(dir.path(), "[text]\nsize = 11\n");
        pump(&seen, |s| s.last().is_some_and(|s| s.size == 11.0));
        assert_eq!(seen.borrow().last().unwrap().size, 11.0);
    }

    /// Replacement row 20 for the file: A writes it, B (a later Terminal) adds a key and sets
    /// another, A reads it again. Unknown keys are notes, never an error, and a write by either
    /// keeps what the other put there.
    #[test]
    fn a_file_written_by_a_later_terminal_still_reads_and_keeps_its_keys() {
        use alder_config::{ConfigStore, Value};
        use alder_terminal_model::settings::{CURSOR_SHAPE, SIZE};
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        write(
            dir.path(),
            "# mine\n[text]\nsize = 16\nfuture-key = 3\n[later]\nsplit = true\n",
        );
        let (config, diagnostics) = store.get(&SCHEMA);
        assert_eq!(Settings::from_config(&config).size, 16.0);
        assert!(diagnostics.iter().all(|d| d.severity() != Severity::Error));
        store
            .set(&SCHEMA, &CURSOR_SHAPE, Value::text("bar"))
            .unwrap();
        store.set(&SCHEMA, &SIZE, Value::Num(12.0)).unwrap();
        let text = std::fs::read_to_string(dir.path().join("user/apps/terminal.toml")).unwrap();
        for kept in ["# mine", "future-key = 3", "[later]", "split = true"] {
            assert!(text.contains(kept), "{kept} was lost");
        }
        let (config, _) = store.get(&SCHEMA);
        let settings = Settings::from_config(&config);
        assert_eq!((settings.size, settings.cursor), (12.0, CursorShape::Bar));
    }

    #[test]
    fn a_missing_file_is_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, _followed) = follow(&store(dir.path()), |_| ());
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn live_file_edits_deliver_tabs_marks_colour_and_ligatures_toggles() {
        glib::MainContext::new()
            .with_thread_default(|| {
                use alder_terminal_model::settings::{WhenStopped, WithoutGrove};
                let dir = tempfile::tempdir().unwrap();
                let seen: Rc<RefCell<Vec<Settings>>> = Rc::default();
                let sink = seen.clone();
                let (initial, _followed) =
                    follow(&store(dir.path()), move |s| sink.borrow_mut().push(s));
                assert_eq!(initial, Settings::default());

                write(
                    dir.path(),
                    "[tabs]\nwhen-stopped = \"ask\"\nwithout-grove = \"groves\"\n\
                     colour-by-grove = false\n[text]\nligatures = false\n\
                     [commands]\nmarks = false\n",
                );
                pump(&seen, |s| {
                    s.last().is_some_and(|v| {
                        v.when_stopped == WhenStopped::Ask
                            && v.without_grove == WithoutGrove::Groves
                            && !v.colour_by_grove
                            && !v.ligatures
                            && !v.marks
                    })
                });
                let toggled = seen.borrow().last().cloned().unwrap();
                assert_eq!(toggled.when_stopped, WhenStopped::Ask);
                assert_eq!(toggled.without_grove, WithoutGrove::Groves);
                assert!(!toggled.colour_by_grove);
                assert!(!toggled.ligatures);
                assert!(!toggled.marks);

                // Flip everything back live without restarting.
                write(
                    dir.path(),
                    "[tabs]\nwhen-stopped = \"start\"\nwithout-grove = \"host\"\n\
                     colour-by-grove = true\n[text]\nligatures = true\n\
                     [commands]\nmarks = true\n",
                );
                pump(&seen, |s| {
                    s.last().is_some_and(|v| {
                        v.when_stopped == WhenStopped::Start
                            && v.without_grove == WithoutGrove::Host
                            && v.colour_by_grove
                            && v.ligatures
                            && v.marks
                    })
                });
                let restored = seen.borrow().last().cloned().unwrap();
                assert_eq!(restored.when_stopped, WhenStopped::Start);
                assert_eq!(restored.without_grove, WithoutGrove::Host);
                assert!(restored.colour_by_grove);
                assert!(restored.ligatures);
                assert!(restored.marks);
            })
            .unwrap();
    }
}
