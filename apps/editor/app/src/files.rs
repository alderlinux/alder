//! Editor's side of the file operations: what goes in and out of a buffer, the one save
//! protocol (`alder_fileops::save`), and the watches that report a change on disk. Nothing here
//! touches GTK, so all of it is tested on `MemFs` and on real files.
use alder_editor_model::{Command, DocumentId, Event, RequestId, State, failed::copy_name};
use alder_fileops::{
    FsError, Name, Path, Stamp, Subscription, Tree, Watch,
    save::{self, SaveError},
};
use std::collections::BTreeMap;

/// How a file ends its lines. A buffer always holds `\n`; `Crlf` is put back on save.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Eol {
    #[default]
    Lf,
    Crlf,
    /// A mix of endings, or a stray `\r`: the text is kept exactly as it is.
    Verbatim,
}

/// What a file's bytes are, for a buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decoded {
    Text {
        text: String,
        eol: Eol,
    },
    /// Not valid UTF-8: shown, never edited, never saved over.
    NotUtf8 {
        lossy: String,
    },
}

pub fn decode(bytes: &[u8]) -> Decoded {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Decoded::NotUtf8 {
            lossy: String::from_utf8_lossy(bytes).into_owned(),
        };
    };
    let crlf = text.matches("\r\n").count();
    let cr = text.matches('\r').count();
    let lf = text.matches('\n').count();
    if cr == 0 {
        Decoded::Text {
            text: text.to_owned(),
            eol: Eol::Lf,
        }
    } else if cr == crlf && crlf == lf {
        Decoded::Text {
            text: text.replace("\r\n", "\n"),
            eol: Eol::Crlf,
        }
    } else {
        Decoded::Text {
            text: text.to_owned(),
            eol: Eol::Verbatim,
        }
    }
}

pub fn encode(text: &str, eol: Eol) -> Vec<u8> {
    match eol {
        Eol::Crlf => text.replace('\n', "\r\n").into_bytes(),
        Eol::Lf | Eol::Verbatim => text.as_bytes().to_vec(),
    }
}

#[cfg(test)]
/// A file read with the stamp it had.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub path: Path,
    pub stamp: Stamp,
    pub content: Decoded,
}

#[cfg(test)]
pub fn open<T: Tree>(tree: &T, path: &Path) -> Result<Opened, FsError> {
    let loaded = save::load(tree, path)?;
    Ok(Opened {
        path: path.clone(),
        stamp: loaded.stamp,
        content: decode(&loaded.bytes),
    })
}

/// A path the person typed or a chooser returned, as the real file: a link is resolved here, at
/// the edge, because the save protocol replaces what it is given and would replace the link.
pub fn real_path(path: &std::path::Path) -> Result<Path, String> {
    let resolved = std::fs::canonicalize(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "no such file".to_owned(),
        std::io::ErrorKind::PermissionDenied => "permission denied".to_owned(),
        _ => "cannot be opened".to_owned(),
    })?;
    let text = resolved.to_str().ok_or("its name is not text")?;
    Path::parse(text).map_err(|e| e.to_string())
}

/// A Save As destination: the folder's links are resolved; the file need not exist. A link
/// at the file itself is followed to what it names.
pub fn destination(path: &std::path::Path) -> Option<Path> {
    if let Ok(real) = real_path(path) {
        return Some(real);
    }
    let folder = std::fs::canonicalize(path.parent()?).ok()?;
    Path::parse(folder.join(path.file_name()?).to_str()?).ok()
}

/// The first name in `folder` for a copy of `name` that nothing has. The write that follows is
/// create-only, so a file that appears meanwhile is not replaced.
pub fn free_name<T: Tree>(tree: &T, folder: &Path, name: &str) -> Result<Path, String> {
    for nth in 1..1000 {
        let name = Name::new(&copy_name(name, nth)).map_err(|e| e.to_string())?;
        let path = folder.join(&name);
        match tree.stat(&path) {
            Err(FsError::NotFound(_)) => return Ok(path),
            Ok(_) => (),
            Err(error) => return Err(reason(&error).to_owned()),
        }
    }
    Err("too many copies".to_owned())
}

/// What a write did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wrote {
    Saved(Stamp),
    /// Refused: the file on disk is not the version that was expected. Nothing was written.
    Changed(Stamp),
    /// Refused: the file is gone. Nothing was written.
    Deleted,
    Failed(FsError),
}

/// `expected` is the model's: a version to replace, or `None` to create and never replace.
pub fn write<T: Tree>(tree: &mut T, path: &Path, bytes: &[u8], expected: Option<&Stamp>) -> Wrote {
    let result = match expected {
        Some(stamp) => save::save(tree, path, bytes, stamp, None),
        None => save::save_new(tree, path, bytes),
    };
    match result {
        Ok(stamp) => Wrote::Saved(stamp),
        Err(SaveError::Changed { disk }) => Wrote::Changed(disk),
        Err(SaveError::Deleted) => Wrote::Deleted,
        Err(SaveError::Failed { error, .. }) => Wrote::Failed(error),
    }
}

pub fn reason(error: &FsError) -> &'static str {
    match error {
        FsError::PermissionDenied(_) => "permission denied",
        FsError::NoSpace(_) => "the disk is full",
        FsError::NotFound(_) => "the folder is gone",
        FsError::Exists(_) => "a file is already there",
        FsError::Disconnected(_) => "the place is not connected",
        FsError::Interrupted => "it was interrupted",
        _ => "the file could not be written",
    }
}

/// Feeds a write's outcome back to the model. `at_origin`: the write was aimed at the
/// document's confirmed file (not a Save As elsewhere), so what it found there is news about
/// that file. Returns what the model asks for next, and what to tell the person if the banner
/// does not already.
pub fn settle(
    state: State,
    id: DocumentId,
    request: RequestId,
    at_origin: bool,
    wrote: Wrote,
) -> (State, Vec<Command>, Option<String>) {
    let mut commands = Vec::new();
    let mut step = |state, event| {
        let (state, command) = alder_editor_model::step(state, event);
        if command != Command::None {
            commands.push(command);
        }
        state
    };
    let (state, note) = match wrote {
        Wrote::Saved(stamp) => (step(state, Event::Saved(id, request, stamp)), None),
        Wrote::Changed(disk) => {
            let state = if at_origin {
                step(state, Event::ChangedOnDisk(id, Some(disk)))
            } else {
                state
            };
            let note = (!at_origin).then(|| "Not saved: a file is already there.".to_owned());
            (step(state, Event::SaveFailed(id, request)), note)
        }
        Wrote::Deleted => {
            let state = if at_origin {
                step(state, Event::ChangedOnDisk(id, None))
            } else {
                state
            };
            (
                step(state, Event::SaveFailed(id, request)),
                Some("Not saved: the file was deleted.".to_owned()),
            )
        }
        // At the document's own file the banner of a failed save says why.
        Wrote::Failed(error) => (
            step(state, Event::SaveFailed(id, request)),
            (!at_origin).then(|| format!("Not saved: {}.", reason(&error))),
        ),
    };
    (state, commands, note)
}

/// What is on disk at `path` now: `Some(None)` only for a confirmed absence, `None` when it
/// cannot be told. A failed stat is never a deletion, and nor is a file that is missing with its
/// folder: that is a drive or a folder that is away.
pub fn observe<T: Tree>(tree: &T, path: &Path) -> Option<Option<Stamp>> {
    let seen = classify(tree.stat(path).map(|entry| entry.stamp))?;
    if seen.is_none()
        && let Some(folder) = path.parent()
        && matches!(tree.stat(&folder), Err(FsError::NotFound(_)))
    {
        return None;
    }
    Some(seen)
}

fn classify(stat: Result<Stamp, FsError>) -> Option<Option<Stamp>> {
    match stat {
        Ok(stamp) => Some(Some(stamp)),
        Err(FsError::NotFound(_)) => Some(None),
        Err(_) => None,
    }
}

struct Watching {
    generation: u64,
    path: Path,
    subscription: Subscription,
}

/// A change reported by the watch that was current when it was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub id: DocumentId,
    pub generation: u64,
    pub path: Path,
}

/// One watch per document, on its confirmed file. Replacing a watch (Save As) drops the old
/// subscription and so everything queued on it; `generation` lets a caller that already holds
/// a batch refuse the stale entries too.
#[derive(Default)]
pub struct Watches {
    next: u64,
    by_doc: BTreeMap<DocumentId, Watching>,
}

impl Watches {
    pub fn set<W: Watch>(
        &mut self,
        fs: &mut W,
        id: DocumentId,
        path: &Path,
    ) -> Result<(), FsError> {
        if self.by_doc.get(&id).is_some_and(|w| &w.path == path) {
            return Ok(());
        }
        let subscription = fs.watch(path)?;
        self.next = self.next.saturating_add(1);
        self.by_doc.insert(
            id,
            Watching {
                generation: self.next,
                path: path.clone(),
                subscription,
            },
        );
        Ok(())
    }

    pub fn retain(&mut self, keep: impl Fn(DocumentId) -> bool) {
        self.by_doc.retain(|id, _| keep(*id));
    }

    /// Every document whose file something happened to since the last call.
    pub fn poll(&self) -> Vec<Seen> {
        self.by_doc
            .iter()
            .filter(|(_, w)| w.subscription.drain().iter().any(|c| c.concerns(&w.path)))
            .map(|(&id, w)| Seen {
                id,
                generation: w.generation,
                path: w.path.clone(),
            })
            .collect()
    }

    /// Whether the watch that saw this is still the document's watch.
    pub fn is_current(&self, seen: &Seen) -> bool {
        self.by_doc
            .get(&seen.id)
            .is_some_and(|w| w.generation == seen.generation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_editor_model::{Caret, File, SaveState, WindowView, step, view};
    use alder_fileops::{FileSpec, MemFs};

    fn p(s: &str) -> Path {
        Path::parse(s).unwrap()
    }

    fn fs() -> MemFs {
        MemFs::build()
            .folder("/home")
            .file("/home/a.txt", FileSpec::text("one\ntwo\n"))
            .file(
                "/home/crlf.txt",
                FileSpec::bytes(b"one\r\ntwo\r\n".to_vec()),
            )
            .file(
                "/home/latin.txt",
                FileSpec::bytes(vec![b'c', b'a', b'f', 0xe9]),
            )
            .finish()
            .unwrap()
    }

    fn status(state: &State) -> SaveState {
        let WindowView::Documents { strip, .. } = view(state).unwrap() else {
            panic!("no document")
        };
        strip.status
    }

    /// Opens `path`, as the window does, and returns the state and the document.
    fn opened(fs: &MemFs, path: &str) -> (State, DocumentId, Stamp) {
        let o = open(fs, &p(path)).unwrap();
        let file = File {
            path: o.path,
            location: None,
        };
        let (state, _) = step(State::default(), Event::Open(file, o.stamp));
        let id = state.current().unwrap();
        (state, id, o.stamp)
    }

    fn write_command(state: State, id: DocumentId) -> (State, Command) {
        let (state, _) = step(state, Event::TextChanged(id));
        step(state, Event::SaveRequested(id))
    }

    #[test]
    fn lf_and_crlf_round_trip_byte_for_byte() {
        let mut fs = fs();
        for (name, bytes) in [
            ("/home/a.txt", &b"one\ntwo\n"[..]),
            ("/home/crlf.txt", &b"one\r\ntwo\r\n"[..]),
        ] {
            let o = open(&fs, &p(name)).unwrap();
            let Decoded::Text { text, eol } = o.content else {
                panic!("not text")
            };
            assert!(!text.contains('\r'));
            let Wrote::Saved(_) = write(&mut fs, &o.path, &encode(&text, eol), Some(&o.stamp))
            else {
                panic!("not saved")
            };
            assert_eq!(fs.read(&o.path).unwrap(), bytes);
        }
        assert!(matches!(
            decode(b"a\r\nb\n"),
            Decoded::Text {
                eol: Eol::Verbatim,
                ..
            }
        ));
        assert_eq!(encode("a\nb", Eol::Verbatim), b"a\nb");
        assert!(
            matches!(decode(b"a\rb"), Decoded::Text { eol: Eol::Verbatim, text } if text == "a\rb")
        );
    }

    #[test]
    fn a_file_that_is_not_utf8_is_not_text() {
        let fs = fs();
        let o = open(&fs, &p("/home/latin.txt")).unwrap();
        assert!(matches!(o.content, Decoded::NotUtf8 { lossy } if lossy == "caf\u{fffd}"));
    }

    #[test]
    fn a_stale_save_is_refused_and_the_document_is_conflicted() {
        let mut fs = fs();
        let (state, id, _) = opened(&fs, "/home/a.txt");
        fs.outside_write(&p("/home/a.txt"), b"theirs, and longer\n")
            .unwrap();
        let (state, cmd) = write_command(state, id);
        let Command::Write {
            request,
            file,
            expected,
            ..
        } = cmd
        else {
            panic!("no write: {cmd:?}")
        };
        let wrote = write(&mut fs, &file.path, b"mine\n", expected.as_ref());
        assert!(matches!(wrote, Wrote::Changed(_)));
        let (state, _, note) = settle(state, id, request, true, wrote);
        assert_eq!(status(&state), SaveState::Conflicted);
        assert_eq!(note, None);
        // Nothing was overwritten, nothing was reloaded, and no temporary file is left.
        assert_eq!(fs.read(&p("/home/a.txt")).unwrap(), b"theirs, and longer\n");
        assert_eq!(fs.list(&p("/home")).unwrap().len(), 3);
        // Another Ctrl+S does not even start a write.
        assert_eq!(step(state, Event::SaveRequested(id)).1, Command::None);
    }

    #[test]
    fn overwrite_is_consent_for_the_version_that_was_shown() {
        let mut fs = fs();
        let (state, id, _) = opened(&fs, "/home/a.txt");
        fs.outside_write(&p("/home/a.txt"), b"theirs, and longer\n")
            .unwrap();
        let (state, cmd) = write_command(state, id);
        let Command::Write {
            request,
            file,
            expected,
            ..
        } = cmd
        else {
            panic!()
        };
        let wrote = write(&mut fs, &file.path, b"mine\n", expected.as_ref());
        let (state, _, _) = settle(state, id, request, true, wrote);
        let (state, cmd) = step(state, Event::Overwrite(id));
        let Command::Write {
            request,
            file,
            expected,
            ..
        } = cmd
        else {
            panic!("no overwrite: {cmd:?}")
        };
        // The file changes once more before the click lands: refused again.
        fs.outside_write(&p("/home/a.txt"), b"theirs again, longer still\n")
            .unwrap();
        let wrote = write(&mut fs, &file.path, b"mine\n", expected.as_ref());
        assert!(matches!(wrote, Wrote::Changed(_)));
        let (state, _, _) = settle(state, id, request, true, wrote);
        assert_eq!(status(&state), SaveState::Conflicted);
        let (state, cmd) = step(state, Event::Overwrite(id));
        let Command::Write {
            request,
            file,
            expected,
            ..
        } = cmd
        else {
            panic!()
        };
        let wrote = write(&mut fs, &file.path, b"mine\n", expected.as_ref());
        assert!(matches!(wrote, Wrote::Saved(_)));
        let (state, _, _) = settle(state, id, request, true, wrote);
        assert_eq!(status(&state), SaveState::Saved);
        assert_eq!(fs.read(&p("/home/a.txt")).unwrap(), b"mine\n");
    }

    #[test]
    fn a_save_that_matches_replaces_and_a_deleted_file_is_not_recreated_silently() {
        let mut fs = fs();
        let (state, id, _) = opened(&fs, "/home/a.txt");
        let (state, cmd) = write_command(state, id);
        let Command::Write {
            request,
            file,
            expected,
            ..
        } = cmd
        else {
            panic!()
        };
        let wrote = write(&mut fs, &file.path, b"edited\n", expected.as_ref());
        let (state, _, note) = settle(state, id, request, true, wrote);
        assert_eq!((status(&state), note), (SaveState::Saved, None));
        assert_eq!(fs.read(&p("/home/a.txt")).unwrap(), b"edited\n");
        fs.outside_remove(&p("/home/a.txt")).unwrap();
        let (state, cmd) = write_command(state, id);
        let Command::Write {
            request,
            file,
            expected,
            ..
        } = cmd
        else {
            panic!()
        };
        let wrote = write(&mut fs, &file.path, b"edited more\n", expected.as_ref());
        assert_eq!(wrote, Wrote::Deleted);
        let (state, _, note) = settle(state, id, request, true, wrote);
        assert_eq!(status(&state), SaveState::Conflicted);
        assert!(note.is_some());
        assert!(fs.stat(&p("/home/a.txt")).is_err());
    }

    #[test]
    fn an_untitled_document_saves_create_only() {
        let mut fs = fs();
        let (state, _) = step(State::default(), Event::NewUntitled);
        let id = state.current().unwrap();
        let (state, _) = step(state, Event::TextChanged(id));
        assert_eq!(
            step(state.clone(), Event::SaveRequested(id)).1,
            Command::ChooseDestination(id)
        );
        let file = |name: &str| File {
            path: p(name),
            location: None,
        };
        // Somebody else made the file meanwhile: it is not replaced.
        let (taken, cmd) = step(state.clone(), Event::SaveAs(id, file("/home/a.txt")));
        let Command::Write {
            request,
            file: f,
            expected,
            ..
        } = cmd
        else {
            panic!()
        };
        assert_eq!(expected, None);
        let wrote = write(&mut fs, &f.path, b"new\n", None);
        assert!(matches!(wrote, Wrote::Failed(FsError::Exists(_))));
        let (taken, _, note) = settle(taken, id, request, false, wrote);
        assert_eq!(status(&taken), SaveState::Edited);
        assert!(note.is_some());
        assert_eq!(fs.read(&p("/home/a.txt")).unwrap(), b"one\ntwo\n");
        let (state, cmd) = step(state, Event::SaveAs(id, file("/home/new.md")));
        let Command::Write {
            request, file: f, ..
        } = cmd
        else {
            panic!()
        };
        let wrote = write(&mut fs, &f.path, b"new\n", None);
        let (state, _, _) = settle(state, id, request, false, wrote);
        assert_eq!(status(&state), SaveState::Saved);
        let WindowView::Documents { strip, .. } = view(&state).unwrap() else {
            panic!()
        };
        assert!(!strip.untitled);
        assert_eq!(strip.name.as_str(), "new.md");
        assert_eq!(strip.language, alder_editor_model::Language::Markdown);
        assert_eq!(strip.caret, Caret::default());
        assert_eq!(fs.read(&p("/home/new.md")).unwrap(), b"new\n");
    }

    #[test]
    fn a_failed_stat_is_not_a_deletion() {
        let fs = fs();
        assert_eq!(
            observe(&fs, &p("/home/a.txt")).map(|s| s.is_some()),
            Some(true)
        );
        assert_eq!(observe(&fs, &p("/home/none")), Some(None));
        // Not an absence: the stat itself failed.
        for error in [
            FsError::PermissionDenied(p("/home/a.txt")),
            FsError::Interrupted,
            FsError::Io,
        ] {
            assert_eq!(classify(Err(error)), None);
        }
    }

    #[test]
    fn watches_report_changes_and_drop_a_replaced_watch() {
        let mut fs = fs();
        let mut watches = Watches::default();
        let (_, id, _) = opened(&fs, "/home/a.txt");
        watches.set(&mut fs, id, &p("/home/a.txt")).unwrap();
        assert!(watches.poll().is_empty());
        fs.outside_write(&p("/home/a.txt"), b"x\n").unwrap();
        let seen = watches.poll();
        assert_eq!(seen.len(), 1);
        assert!(watches.is_current(&seen[0]));
        // A delayed callback of the old watch, after Save As moved the document.
        fs.outside_write(&p("/home/a.txt"), b"xy\n").unwrap();
        watches.set(&mut fs, id, &p("/home/new.md")).unwrap_err();
        fs.outside_write(&p("/home/new.md"), b"z\n").unwrap();
        watches.set(&mut fs, id, &p("/home/new.md")).unwrap();
        assert!(!watches.is_current(&seen[0]));
        assert!(watches.poll().is_empty());
        fs.outside_write(&p("/home/a.txt"), b"late\n").unwrap();
        assert!(watches.poll().is_empty());
        fs.outside_write(&p("/home/new.md"), b"zz\n").unwrap();
        assert_eq!(watches.poll().len(), 1);
        watches.retain(|_| false);
        fs.outside_write(&p("/home/new.md"), b"zzz\n").unwrap();
        assert!(watches.poll().is_empty());
    }

    struct Dir(std::path::PathBuf);
    impl Dir {
        fn new(tag: &str) -> Dir {
            let dir =
                std::env::temp_dir().join(format!("alder-editor-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Dir(std::fs::canonicalize(dir).unwrap())
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn real_files_open_and_save_through_gio_and_keep_their_link_and_mode() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = Dir::new("real");
        let real = dir.0.join("notes.txt");
        std::fs::write(&real, b"one\r\ntwo\r\n").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o640)).unwrap();
        let link = dir.0.join("link.txt");
        symlink(&real, &link).unwrap();
        // Resolved at the edge: the link is never replaced by a file.
        let path = real_path(&link).unwrap();
        assert_eq!(Path::parse(real.to_str().unwrap()).unwrap(), path);
        let mut fs = alder_fileops_gio::GioFs::new();
        let o = open(&fs, &path).unwrap();
        let Decoded::Text { text, eol } = o.content else {
            panic!()
        };
        assert_eq!(eol, Eol::Crlf);
        let edited = format!("{text}three\n");
        let Wrote::Saved(stamp) = write(&mut fs, &path, &encode(&edited, eol), Some(&o.stamp))
        else {
            panic!("not saved")
        };
        assert_eq!(std::fs::read(&real).unwrap(), b"one\r\ntwo\r\nthree\r\n");
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            std::fs::metadata(&real).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert!(stamp.matches(&fs.stat(&path).unwrap().stamp));
        // Another program changes it: the next save is refused and the file is untouched.
        std::fs::write(&real, b"changed by someone else, longer\n").unwrap();
        let wrote = write(&mut fs, &path, b"mine\n", Some(&stamp));
        assert!(matches!(wrote, Wrote::Changed(_)));
        assert_eq!(
            std::fs::read(&real).unwrap(),
            b"changed by someone else, longer\n"
        );
        // No leftover temporary files.
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 2);
        assert!(real_path(&dir.0.join("missing")).is_err());
    }

    #[test]
    fn a_real_watch_sees_an_outside_change() {
        let dir = Dir::new("watch");
        let real = dir.0.join("w.txt");
        std::fs::write(&real, b"a\n").unwrap();
        let path = real_path(&real).unwrap();
        let mut fs = alder_fileops_gio::GioFs::new();
        let (_, id, _) = opened_real(&fs, &path);
        let mut watches = Watches::default();
        watches.set(&mut fs, id, &path).unwrap();
        std::fs::write(&real, b"b, longer\n").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut seen = Vec::new();
        while seen.is_empty() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
            seen = watches.poll();
        }
        assert_eq!(seen.len(), 1);
        assert_eq!(observe(&fs, &path).map(|s| s.is_some()), Some(true));
    }

    fn opened_real(fs: &alder_fileops_gio::GioFs, path: &Path) -> (State, DocumentId, Stamp) {
        let o = open(fs, path).unwrap();
        let file = File {
            path: o.path,
            location: None,
        };
        let (state, _) = step(State::default(), Event::Open(file, o.stamp));
        let id = state.current().unwrap();
        (state, id, o.stamp)
    }
}
