use super::*;
use alder_fileops::{FileSpec, MemFs, WriteMode};
use std::cell::RefCell;

fn p(s: &str) -> Path {
    let Ok(path) = Path::parse(s) else {
        panic!("bad path {s}")
    };
    path
}

fn memfs() -> MemFs {
    let Ok(fs) = MemFs::build()
        .folder("/home")
        .folder("/state")
        .file("/home/a.txt", FileSpec::text(""))
        .finish()
    else {
        panic!("no fs")
    };
    fs
}

fn settings(save_as_you_type: bool) -> Settings {
    Settings {
        save_as_you_type,
        keep_untitled: true,
    }
}

/// The window without its widgets: a model, its buffers and the driver.
struct Editor<T: Tree> {
    tree: T,
    persist: Persist,
    state: State,
    buffers: BTreeMap<DocumentId, String>,
    messages: Vec<String>,
}

impl<T: Tree> Editor<T> {
    fn start(mut tree: T, root: &Path, settings: Settings) -> Self {
        let mut persist = Persist::new(Some(Store::new(root.clone())));
        let restored = persist.restore(&mut tree, settings, Clock { now: 0, wall: 0 });
        Self {
            tree,
            persist,
            state: restored.state,
            buffers: restored.texts,
            messages: restored.messages,
        }
    }

    fn event(&mut self, event: Event, now: u64) {
        let buffers = RefCell::new(&self.buffers);
        let (state, out) = self.persist.perform(
            &mut self.tree,
            std::mem::take(&mut self.state),
            event,
            &|id| buffers.borrow().get(&id).cloned(),
            Clock { now, wall: now },
        );
        self.state = state;
        self.messages.extend(out.messages);
    }

    fn tick(&mut self, now: u64) {
        let buffers = &self.buffers;
        let (state, out) = self.persist.tick(
            &mut self.tree,
            std::mem::take(&mut self.state),
            &|id| buffers.get(&id).cloned(),
            Clock { now, wall: now },
        );
        self.state = state;
        self.messages.extend(out.messages);
        self.persist.save_session(&mut self.tree, &self.state);
    }

    fn untitled(&mut self) -> DocumentId {
        self.event(Event::NewUntitled, 0);
        let Some(id) = self.state.current() else {
            panic!("no document")
        };
        self.buffers.insert(id, String::new());
        id
    }

    fn open(&mut self, path: &str) -> DocumentId {
        let file = model::File {
            path: p(path),
            location: None,
        };
        let (state, opened) =
            self.persist
                .open(&mut self.tree, std::mem::take(&mut self.state), file);
        self.state = state;
        let Ok((id, text)) = opened else {
            panic!("cannot open {path}")
        };
        self.buffers.insert(id, text);
        id
    }

    fn type_text(&mut self, id: DocumentId, more: &str, now: u64) {
        self.buffers.entry(id).or_default().push_str(more);
        self.event(Event::TextChanged(id), now);
    }

    fn front_text(&self) -> String {
        self.state
            .current()
            .and_then(|id| self.buffers.get(&id).cloned())
            .unwrap_or_default()
    }

    /// The detail of the failed-save banner, when there is one.
    fn banner(&self, id: DocumentId) -> Option<String> {
        let text = self.buffers.get(&id).map_or("", String::as_str);
        self.persist
            .failed_banner(&self.state, id, "a.md", text)
            .and_then(|b| b.detail)
            .map(|d| d.as_str().to_owned())
    }

    fn drafts(&self) -> usize {
        self.persist
            .store
            .as_ref()
            .map_or(0, |s| s.read(&self.tree).drafts.len())
    }
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Untitled,
    Autosaved,
    Manual,
    /// Another program writes the file half way through.
    Conflicted,
}

const TICK: u64 = 250;

/// Types for a minute of logical time, continuously and with pauses, until the cut. Returns
/// every version of the text with the time it appeared, and when the process died.
fn session(kind: Kind, cut: u32) -> (MemFs, Vec<(u64, String)>, Option<u64>) {
    let mut editor = Editor::start(
        memfs(),
        &p("/state"),
        settings(!matches!(kind, Kind::Manual)),
    );
    let id = match kind {
        Kind::Untitled => editor.untitled(),
        _ => editor.open("/home/a.txt"),
    };
    editor.persist.save_session(&mut editor.tree, &editor.state);
    let start = editor.tree.effects_applied();
    editor.tree.cut_after(start.saturating_add(cut));
    let mut versions = vec![(0, String::new())];
    for step in 1..=240u64 {
        let now = step * TICK;
        // Twenty seconds without a pause, then bursts.
        let typing = now <= 20_000 || step % 11 < 4;
        if typing {
            editor.type_text(id, "x", now);
            let text = editor.buffers.get(&id).cloned().unwrap_or_default();
            versions.push((now, text));
        }
        if matches!(kind, Kind::Conflicted) && step == 90 {
            // The cut does not count what other programs do.
            let _ = editor.tree.outside_write(&p("/home/a.txt"), b"theirs");
            editor.event(Event::ChangedOnDisk(id, stamp_of(&editor.tree)), now);
        }
        let due_before = editor.persist.unkept.contains(&id);
        let effects = editor.tree.effects_applied();
        editor.tick(now);
        // A write that could not finish is the moment the process died.
        let stopped = editor.tree.effects_applied() == start.saturating_add(cut);
        let failed = !editor.messages.is_empty()
            || editor.persist.docs.values().any(|m| m.failure.is_some())
            || (due_before
                && effects != editor.tree.effects_applied()
                && editor.persist.unkept.contains(&id));
        if stopped && (failed || editor.persist.drafts_failing) {
            return (editor.tree, versions, Some(now));
        }
    }
    (editor.tree, versions, None)
}

fn stamp_of(tree: &MemFs) -> Option<Stamp> {
    tree.stat(&p("/home/a.txt")).ok().map(|e| e.stamp)
}

/// ED2: cut after every effect of a minute's typing, restart, and the text is one the buffer
/// held no more than ten seconds before the cut.
#[test]
fn ed2_loss_is_bounded() {
    for kind in [
        Kind::Untitled,
        Kind::Autosaved,
        Kind::Manual,
        Kind::Conflicted,
    ] {
        let mut cuts = 0;
        for cut in 0.. {
            let (mut tree, versions, died) = session(kind, cut);
            let Some(died) = died.or_else(|| versions.last().map(|v| v.0 + 15_000)) else {
                panic!("no versions")
            };
            let finished = tree.effects_applied();
            tree.clear_fault();
            let editor = Editor::start(tree, &p("/state"), settings(!matches!(kind, Kind::Manual)));
            let recovered = editor.front_text();
            // A version is good until the next one replaces it.
            let fresh = versions.iter().enumerate().any(|(i, (_, text))| {
                *text == recovered
                    && versions
                        .get(i + 1)
                        .is_none_or(|(until, _)| *until + 10_000 >= died)
            });
            // Another program replaced the file and the process died before the draft of
            // Editor's own text was written: its bytes are what there is.
            let replaced =
                matches!(kind, Kind::Conflicted) && died == 90 * TICK && recovered == "theirs";
            assert!(
                fresh || replaced,
                "{kind:?} cut {cut} at {died}: recovered {} of {} characters",
                recovered.len(),
                versions
                    .iter()
                    .rfind(|v| v.0 <= died)
                    .map_or(0, |v| v.1.len()),
            );
            // Another program's text is never overwritten without consent.
            if matches!(kind, Kind::Conflicted) && versions.iter().any(|v| v.0 > 22_500) {
                let disk = editor.tree.read(&p("/home/a.txt")).unwrap_or_default();
                assert!(
                    finished == 0 || disk == b"theirs" || died <= 22_750,
                    "cut {cut}"
                );
            }
            cuts = cut;
            // The whole session ran without reaching the cut.
            if versions.len() > 100 && died > 60_000 {
                break;
            }
        }
        assert!(cuts > 20, "{kind:?}: only {cuts} cuts");
    }
}

#[test]
fn an_untitled_document_comes_back_with_its_number_and_tabs_keep_their_order() {
    let mut editor = Editor::start(memfs(), &p("/state"), settings(true));
    let file = editor.open("/home/a.txt");
    let first = editor.untitled();
    editor.type_text(first, "one", 0);
    let second = editor.untitled();
    editor.type_text(second, "two", 0);
    editor.event(Event::Select(first), 0);
    editor.type_text(file, "saved", 0);
    editor.tick(2_000);
    assert_eq!(
        editor.tree.read(&p("/home/a.txt")).ok(),
        Some(b"saved".to_vec())
    );
    assert_eq!(editor.drafts(), 2);
    let back = Editor::start(editor.tree, &p("/state"), settings(true));
    let Ok(WindowView::Documents { tabs, .. }) = model::view(&back.state) else {
        panic!("no tabs")
    };
    assert_eq!(
        tabs.iter()
            .map(|t| (t.name.as_str(), t.current))
            .collect::<Vec<_>>(),
        [
            ("a.txt", false),
            ("Untitled 1", true),
            ("Untitled 2", false)
        ]
    );
    assert_eq!(back.front_text(), "one");
}

#[test]
fn ed4_the_draft_goes_once_the_save_as_lands_and_not_before() {
    let mut editor = Editor::start(memfs(), &p("/state"), settings(true));
    let id = editor.untitled();
    editor.type_text(id, "text", 0);
    editor.tick(1_000);
    assert_eq!(editor.drafts(), 1);
    // The destination is taken: nothing is replaced and the draft stays.
    let file = |path: &str| model::File {
        path: p(path),
        location: None,
    };
    editor.event(Event::SaveAs(id, file("/home/a.txt")), 1_000);
    assert_eq!(editor.drafts(), 1);
    editor.event(Event::SaveAs(id, file("/home/b.txt")), 1_000);
    assert_eq!(editor.drafts(), 0);
    assert_eq!(
        editor.tree.read(&p("/home/b.txt")).ok(),
        Some(b"text".to_vec())
    );
}

#[test]
fn a_save_that_fails_is_drafted_and_saved_when_the_place_comes_back() {
    let mut editor = Editor::start(memfs(), &p("/state"), settings(true));
    let id = editor.open("/home/a.txt");
    editor.type_text(id, "kept", 0);
    let next = editor.tree.effects_applied();
    editor
        .tree
        .fail_after(next, FsError::NoSpace(p("/home/a.txt")));
    editor.tick(1_000);
    // The banner says it; no toast says it again.
    assert!(editor.messages.is_empty());
    let banner = editor.banner(id).unwrap_or_default();
    assert!(banner.starts_with("There is no room left"), "{banner}");
    assert_eq!(editor.drafts(), 1);
    // The next start tries again, and the draft goes when it has worked.
    let mut back = Editor::start(editor.tree, &p("/state"), settings(true));
    assert_eq!(back.front_text(), "kept");
    back.tick(1_000);
    assert_eq!(
        back.tree.read(&p("/home/a.txt")).ok(),
        Some(b"kept".to_vec())
    );
    assert_eq!(back.drafts(), 0);
}

#[test]
fn a_draft_of_a_file_that_changed_meanwhile_is_conflicted_and_keeps_both() {
    let mut editor = Editor::start(memfs(), &p("/state"), settings(false));
    let id = editor.open("/home/a.txt");
    editor.type_text(id, "mine", 0);
    editor.tick(1_000);
    let mut tree = editor.tree;
    assert!(tree.outside_write(&p("/home/a.txt"), b"theirs").is_ok());
    for _ in 0..2 {
        // Twice: a second restart still knows it was never agreed to.
        let mut back = Editor::start(tree, &p("/state"), settings(true));
        assert_eq!(back.front_text(), "mine");
        let Some(id) = back.state.current() else {
            panic!("no document")
        };
        assert_eq!(status(&back.state, id), Some(SaveState::Conflicted));
        back.type_text(id, "!", 0);
        back.tick(20_000);
        assert_eq!(
            back.tree.read(&p("/home/a.txt")).ok(),
            Some(b"theirs".to_vec())
        );
        back.buffers.insert(id, "mine".into());
        back.event(Event::TextChanged(id), 30_000);
        back.tick(40_000);
        tree = back.tree;
    }
}

#[test]
fn closing_a_file_saves_it_and_a_tab_that_cannot_save_comes_back_when_opened() {
    let mut editor = Editor::start(memfs(), &p("/state"), settings(true));
    let id = editor.open("/home/a.txt");
    editor.type_text(id, "now", 0);
    editor.event(Event::Close(id), 0);
    assert_eq!(
        editor.tree.read(&p("/home/a.txt")).ok(),
        Some(b"now".to_vec())
    );
    assert_eq!(editor.state.current(), None);
    let mut editor = Editor::start(editor.tree, &p("/state"), settings(false));
    editor.persist.retain(|_| false);
    let id = editor.open("/home/a.txt");
    editor.type_text(id, " later", 0);
    editor.event(Event::Close(id), 0);
    editor.persist.retain(|_| false);
    assert_eq!(
        editor.tree.read(&p("/home/a.txt")).ok(),
        Some(b"now".to_vec())
    );
    let id = editor.open("/home/a.txt");
    assert_eq!(
        editor.buffers.get(&id).map(String::as_str),
        Some("now later")
    );
}

#[test]
fn without_keeping_untitled_documents_quit_removes_their_drafts_and_no_others() {
    let mut editor = Editor::start(
        memfs(),
        &p("/state"),
        Settings {
            save_as_you_type: false,
            keep_untitled: false,
        },
    );
    let file = editor.open("/home/a.txt");
    editor.type_text(file, "f", 0);
    let id = editor.untitled();
    editor.type_text(id, "u", 0);
    editor.tick(1_000);
    assert_eq!(editor.drafts(), 2);
    editor.state = editor
        .persist
        .quit(&mut editor.tree, std::mem::take(&mut editor.state));
    assert_eq!(editor.drafts(), 1);
}

/// `/home` is a link to `var/home` on an installed system (#1146).
#[test]
fn drafts_work_when_home_is_a_link() {
    let Ok(dir) = tempfile::tempdir() else {
        panic!("no folder")
    };
    let made = std::fs::create_dir_all(dir.path().join("var/home/me"))
        .and_then(|()| std::os::unix::fs::symlink("var/home", dir.path().join("home")));
    assert!(made.is_ok());
    let state_home = dir.path().join("home/me/.local/state");
    let Ok(root) = state_root(&state_home) else {
        panic!("no state folder")
    };
    assert!(root.to_string().contains("/var/home/me/"), "{root}");
    let fs = alder_fileops_gio::GioFs::new();
    let mut editor = Editor::start(fs, &root, settings(true));
    let id = editor.untitled();
    editor.type_text(id, "through the link", 0);
    editor.tick(1_000);
    assert!(editor.messages.is_empty(), "{:?}", editor.messages);
    let back = Editor::start(alder_fileops_gio::GioFs::new(), &root, settings(true));
    assert_eq!(back.front_text(), "through the link");
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(root.to_string()).map(|m| m.permissions().mode() & 0o777);
    assert_eq!(mode.ok(), Some(0o700));
}

const CHILD: &str = "ALDER_EDITOR_KILL_DIR";

fn numbers(upto: u64) -> String {
    (1..=upto).map(|n| format!("{n}\n")).collect()
}

/// The process that is killed: not a test by itself. It types a number into an untitled
/// document and into a file, writes both, then says which number is on disk.
#[test]
#[ignore = "run by killed_at_any_moment_nothing_acknowledged_is_lost"]
fn kill_child() {
    use std::io::Write;
    let Ok(dir) = std::env::var(CHILD) else {
        return;
    };
    let root = p(&format!("{dir}/state"));
    let mut editor = Editor::start(alder_fileops_gio::GioFs::new(), &root, settings(true));
    let file = editor.open(&format!("{dir}/a.txt"));
    let untitled = editor.untitled();
    for n in 1..100_000u64 {
        let now = n * 10_000;
        editor.type_text(file, &format!("{n}\n"), now);
        editor.type_text(untitled, &format!("{n}\n"), now);
        editor.tick(now + 1_000);
        let mut out = std::io::stdout();
        if writeln!(out, "\nack {n}")
            .and_then(|()| out.flush())
            .is_err()
        {
            return;
        }
    }
}

/// SIGKILL a real process writing real files, at many moments, and start again.
#[test]
fn killed_at_any_moment_nothing_acknowledged_is_lost() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    for round in 0..40u64 {
        let Ok(dir) = tempfile::tempdir() else {
            panic!("no folder")
        };
        let Ok(path) = dir.path().canonicalize() else {
            panic!("no path")
        };
        let made = std::fs::create_dir(path.join("state"))
            .and_then(|()| std::fs::write(path.join("a.txt"), ""));
        assert!(made.is_ok());
        let Ok(exe) = std::env::current_exe() else {
            panic!("no test binary")
        };
        let child = Command::new(exe)
            .args([
                "--exact",
                "persist::tests::kill_child",
                "--ignored",
                "--nocapture",
            ])
            .env(CHILD, &path)
            .stdout(Stdio::piped())
            .spawn();
        let Ok(mut child) = child else {
            panic!("no child")
        };
        let Some(out) = child.stdout.take() else {
            panic!("no pipe")
        };
        let mut lines = BufReader::new(out).lines().map_while(Result::ok);
        let mut acked = 0;
        let wanted = 1 + round % 13;
        for line in lines.by_ref() {
            if let Some(n) = line.strip_prefix("ack ").and_then(|n| n.parse().ok()) {
                acked = n;
                if acked >= wanted {
                    break;
                }
            }
        }
        // Somewhere inside the writes that follow.
        std::thread::sleep(std::time::Duration::from_micros((round * 997) % 20_000));
        assert!(child.kill().is_ok() && child.wait().is_ok());
        for line in lines {
            if let Some(n) = line.strip_prefix("ack ").and_then(|n| n.parse().ok()) {
                acked = n;
            }
        }
        assert!(
            acked >= wanted,
            "round {round}: the child stopped by itself"
        );

        let root = p(&format!("{}/state", path.display()));
        let back = Editor::start(alder_fileops_gio::GioFs::new(), &root, settings(true));
        assert!(
            back.messages.is_empty(),
            "round {round}: {:?}",
            back.messages
        );
        let Ok(WindowView::Documents { tabs, .. }) = model::view(&back.state) else {
            panic!("round {round}: nothing came back")
        };
        assert_eq!(tabs.len(), 2, "round {round}");
        for tab in tabs {
            let text = back.buffers.get(&tab.id).cloned().unwrap_or_default();
            let lines = text.lines().count() as u64;
            assert!(
                lines >= acked && text == numbers(lines),
                "round {round}, {}: {lines} whole lines, {acked} acknowledged",
                tab.name.as_str()
            );
        }
    }
}

const STICK: &str = "/run/media/example/Stick";
const ON_STICK: &str = "/run/media/example/Stick/a.md";

fn on_stick() -> MemFs {
    let Ok(fs) = MemFs::build()
        .folder("/state")
        .folder("/home/Documents")
        .file(ON_STICK, FileSpec::text("one\n"))
        .finish()
    else {
        panic!("no fs")
    };
    fs
}

fn pull(tree: &mut MemFs) {
    assert!(tree.remove(&p(ON_STICK)).is_ok());
    assert!(tree.remove(&p(STICK)).is_ok());
}

/// The same drive, mounted again: every entry is a new one.
fn plug(tree: &mut MemFs, bytes: &[u8]) {
    assert!(tree.create_folder(&p(STICK)).is_ok());
    assert!(
        tree.write(&p(ON_STICK), bytes, WriteMode::CreateNew)
            .is_ok()
    );
}

/// Editor with two unsaved lines typed after the drive was pulled.
fn pulled() -> (Editor<MemFs>, DocumentId) {
    let mut editor = Editor::start(on_stick(), &p("/state"), settings(true));
    let id = editor.open(ON_STICK);
    pull(&mut editor.tree);
    // The watch hears it: a file missing with its folder is not a deletion.
    assert_eq!(files::observe(&editor.tree, &p(ON_STICK)), None);
    editor.type_text(id, "two\nthree\n", 0);
    editor.tick(1_000);
    (editor, id)
}

#[test]
fn a_pulled_drive_warns_keeps_the_text_and_is_written_when_it_is_back() {
    let (mut editor, id) = pulled();
    assert!(editor.state.save_failed(id));
    assert_eq!(status(&editor.state, id), Some(SaveState::Edited));
    assert_eq!(
        editor.banner(id).as_deref(),
        Some(
            "The drive \u{201c}Stick\u{201d} was removed. Your 2 unsaved lines are kept safe in Editor and nothing is lost; Editor tries again when the drive is back."
        )
    );
    assert_eq!(editor.drafts(), 1);
    // Still away: nothing is written and nothing new is said.
    let effects = editor.tree.effects_applied();
    editor.tick(1_000 + RETRY_MS);
    assert_eq!(editor.tree.effects_applied(), effects);
    plug(&mut editor.tree, b"one\n");
    // No edit: the place coming back is enough.
    editor.tick(1_000 + 2 * RETRY_MS);
    assert_eq!(
        editor.tree.read(&p(ON_STICK)).ok(),
        Some(b"one\ntwo\nthree\n".to_vec())
    );
    assert!(!editor.state.save_failed(id));
    assert_eq!(editor.banner(id), None);
    assert_eq!(editor.drafts(), 0);
    assert!(editor.messages.is_empty(), "{:?}", editor.messages);
}

#[test]
fn a_failed_save_survives_a_restart_while_the_place_is_still_away() {
    let (editor, _) = pulled();
    let mut back = Editor::start(editor.tree, &p("/state"), settings(true));
    let Some(id) = back.state.current() else {
        panic!("nothing came back")
    };
    assert_eq!(back.front_text(), "one\ntwo\nthree\n");
    assert!(back.state.save_failed(id));
    back.tick(1_000);
    assert!(back.banner(id).is_some_and(|b| b.contains("was removed")));
    plug(&mut back.tree, b"one\n");
    back.tick(1_000 + RETRY_MS);
    assert_eq!(
        back.tree.read(&p(ON_STICK)).ok(),
        Some(b"one\ntwo\nthree\n".to_vec())
    );
    assert!(!back.state.save_failed(id));
    assert_eq!(back.drafts(), 0);
}

#[test]
fn the_offered_copy_goes_beside_what_is_there_and_clears_the_warning() {
    let (mut editor, id) = pulled();
    let taken = p("/home/Documents/a.md");
    assert!(
        editor
            .tree
            .write(&taken, b"theirs", WriteMode::CreateNew)
            .is_ok()
    );
    let Ok(path) = files::free_name(&editor.tree, &p("/home/Documents"), "a.md") else {
        panic!("no name")
    };
    assert_eq!(path, p("/home/Documents/a 2.md"));
    let file = model::File {
        path: path.clone(),
        location: None,
    };
    editor.event(Event::SaveAs(id, file), 2_000);
    assert_eq!(
        editor.tree.read(&path).ok(),
        Some(b"one\ntwo\nthree\n".to_vec())
    );
    assert_eq!(editor.tree.read(&taken).ok(), Some(b"theirs".to_vec()));
    assert!(!editor.state.save_failed(id));
    assert_eq!(editor.drafts(), 0);
    assert!(editor.messages.is_empty(), "{:?}", editor.messages);
}

proptest::proptest! {
    /// Whatever is on the drive when it returns, it is replaced only if it is the text Editor
    /// last saw there, or the very text in the buffer.
    #[test]
    fn ed12_a_returned_file_is_replaced_only_if_editor_has_seen_its_bytes(
        found in proptest::prop_oneof![
            proptest::strategy::Just(b"one\n".to_vec()),
            proptest::strategy::Just(b"one\ntwo\nthree\n".to_vec()),
            proptest::collection::vec(proptest::prelude::any::<u8>(), 0..24),
        ],
    ) {
        let (mut editor, id) = pulled();
        plug(&mut editor.tree, &found);
        editor.tick(1_000 + RETRY_MS);
        editor.tick(1_000 + 2 * RETRY_MS);
        let now = editor.tree.read(&p(ON_STICK)).ok();
        let buffer = b"one\ntwo\nthree\n".to_vec();
        if found == b"one\n" || found == buffer {
            proptest::prop_assert_eq!(now, Some(buffer));
            proptest::prop_assert_eq!(editor.drafts(), 0);
        } else {
            proptest::prop_assert_eq!(now, Some(found));
            proptest::prop_assert_eq!(status(&editor.state, id), Some(SaveState::Conflicted));
            proptest::prop_assert_eq!(editor.drafts(), 1);
        }
    }
}
