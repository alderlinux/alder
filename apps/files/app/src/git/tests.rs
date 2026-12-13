use super::*;
use alder_fileops::Name;
use alder_fileops_gio::convert;
use alder_files_model::project::Mark;
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, time::SystemTime};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

// Build a disposable index and two loose commits from data. No Git executable,
// global config or init templates, including during setup.
fn checkout(root: &LocalPath) -> TestResult<Path> {
    let git = root.join(".git");
    for dir in ["objects", "refs/heads", "refs/remotes/origin"] {
        fs::create_dir_all(git.join(dir))?;
    }
    fs::write(git.join("HEAD"), "ref: refs/heads/main\n")?;
    let repo = gix::open::Options::isolated().open(root)?;
    let tree = |files: &[&str]| -> gix::Result<gix::ObjectId> {
        let id = repo.write_blob(b"before\n")?.detach();
        let entries = files
            .iter()
            .map(|name| gix::objs::tree::Entry {
                mode: gix::objs::tree::EntryKind::Blob.into(),
                filename: (*name).into(),
                oid: id,
            })
            .collect();
        Ok(repo.write_object(gix::objs::Tree { entries })?.detach())
    };
    let initial = tree(&["example.txt"])?;
    let staged = tree(&["added.txt", "example.txt"])?;
    let commit = |parents: &str| -> gix::Result<gix::ObjectId> {
        let actor = "Example <person@example.org> 1700000000 +0000";
        let data =
            format!("tree {initial}\n{parents}author {actor}\ncommitter {actor}\n\nExample\n");
        let object = gix::objs::CommitRef::from_bytes(data.as_bytes(), repo.object_hash())?;
        Ok(repo.write_object(object)?.detach())
    };
    let base = commit("")?;
    let head = commit(&format!("parent {base}\n"))?;
    fs::write(git.join("refs/heads/main"), format!("{head}\n"))?;
    fs::write(git.join("refs/remotes/origin/main"), format!("{base}\n"))?;
    repo.index_from_tree(&staged)?
        .write_to(fs::File::create(git.join("index"))?, Default::default())?;
    fs::write(root.join("added.txt"), "before\n")?;
    fs::write(root.join("example.txt"), "edited\n")?;
    fs::write(root.join(".gitignore"), "target/\n")?;
    fs::create_dir(root.join("target"))?;
    fs::write(root.join("target/output"), "ignored")?;
    fs::create_dir(root.join("src"))?;
    fs::write(root.join("src/new"), "untracked")?;
    convert::path_of(root).ok_or_else(|| "invalid test folder".into())
}

#[derive(Debug, PartialEq)]
struct Snapshot(BTreeMap<PathBuf, (SystemTime, Option<Vec<u8>>)>);

fn snapshot(root: &LocalPath) -> TestResult<Snapshot> {
    let mut pending = vec![root.to_owned()];
    let mut contents = BTreeMap::new();
    while let Some(path) = pending.pop() {
        let meta = path.metadata()?;
        let data = if meta.is_dir() {
            for entry in fs::read_dir(&path)? {
                pending.push(entry?.path());
            }
            None
        } else {
            Some(fs::read(&path)?)
        };
        contents.insert(path, (meta.modified()?, data));
    }
    Ok(Snapshot(contents))
}

#[test]
fn fl6_git_is_read_only() -> TestResult {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("sample project");
    let folder = checkout(&root)?;
    let hooks = temp.path().join("hooks");
    let marker = hooks.join("ran");
    fs::create_dir(&hooks)?;
    let probe = hooks.join("post-index-change");
    fs::write(&probe, "#!/bin/sh\n: > \"${0%/*}/ran\"\n")?;
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o700))?;
    fs::write(
        root.join(".gitattributes"),
        "*.txt filter=sample diff=sample\n",
    )?;
    fs::write(
        root.join(".git/config"),
        format!(
            r#"[core]
    symlinks = false
    hooksPath = "{hooks}"
    fsmonitor = "{probe}"
[filter "sample"]
    clean = "{probe}"
    smudge = "{probe}"
    process = "{probe}"
    required = true
[diff]
    external = "{probe}"
[diff "sample"]
    command = "{probe}"
    textconv = "{probe}"
[branch "main"]
    remote = origin
    merge = refs/heads/main
[remote "origin"]
    fetch = +refs/heads/*:refs/remotes/origin/*
"#,
            hooks = hooks.display(),
            probe = probe.display()
        ),
    )?;
    let before = snapshot(&root)?;
    let status = Scan::new().checkout(&folder).ok_or("missing checkout")?;
    assert!(!marker.exists());
    assert!(snapshot(&root)? == before, "checkout snapshot changed");
    assert_eq!(status.branch, "main");
    assert_eq!(status.ahead_behind, Some((1, 0)));
    let changes = status.changes.ok_or("incomplete status")?;
    for (name, mark) in [
        ("example.txt", Mark::File(Change::Modified)),
        ("added.txt", Mark::File(Change::Added)),
        ("target", Mark::File(Change::Ignored)),
        ("src", Mark::Inside(1)),
    ] {
        assert_eq!(
            changes.marks.get(&Name::new(name)?),
            Some(&mark),
            "{changes:?}"
        );
    }
    fs::write(root.join("example.txt"), "before\n")?;
    let before_refresh = snapshot(&root)?;
    let next = Scan::new().checkout(&folder).ok_or("missing refresh")?;
    assert!(
        snapshot(&root)? == before_refresh,
        "refresh changed checkout"
    );
    assert!(
        !next
            .changes
            .ok_or("incomplete refresh")?
            .marks
            .contains_key(&Name::new("example.txt")?)
    );
    assert!(!marker.exists());
    Ok(())
}

#[test]
fn interrupted_and_oversized_status_never_publish_partial_marks() -> TestResult {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let folder = checkout(root)?;
    let scan = Scan::new();
    scan.cancel();
    let cancelled = scan.checkout(&folder).ok_or("missing branch")?;
    assert_eq!(cancelled.branch, "main");
    assert_eq!(cancelled.changes, None);
    fs::File::create(root.join(".git/index"))?.set_len(MAX_INDEX_BYTES.saturating_add(1))?;
    let large = Scan::new().checkout(&folder).ok_or("missing branch")?;
    assert_eq!(large, cancelled);
    Ok(())
}
