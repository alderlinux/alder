//! The real tree and the real process table, under the same service logic the in-memory ones
//! run: links at every depth (AD2), the owner, group and mode kept, a created file `root:root`
//! `0644` (when run as root; otherwise the ownership change is refused and nothing is left),
//! non-files, and a signal through a `pidfd` to a real child (AD6).

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::Path;
use std::process::Command;

use alder_admin::{
    AdminError, Backend, Caller, FakeAuthority, Hash, MAX_BYTES, MemJournal, Refusal, Service,
    Verdict,
};
use alder_admind::{RealProcs, RealTree};

type Real = Service<RealTree, RealProcs, FakeAuthority, MemJournal>;

fn service(root: &Path) -> Real {
    Service::new(
        RealTree::open(root).expect("open the root"),
        RealProcs::new("/proc"),
        FakeAuthority::saying(Verdict::Yes),
        MemJournal::default(),
    )
}

fn caller() -> Caller {
    Caller {
        bus_name: ":1.1".to_owned(),
        uid: Some(1000),
        pid: Some(1),
    }
}

fn is_root() -> bool {
    rustix::process::getuid().is_root()
}

fn leftovers(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).expect("read_dir").flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with(".alder-admin.") {
                out.push(name);
            }
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&e.path(), out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, &mut out);
    out
}

#[test]
fn ad2_no_link_followed_on_real_files() {
    // A tree with /a/b/c.conf, and outside it a folder holding the file a link would reach.
    for depth in 0..3 {
        for exists in [true, false] {
            let dir = tempfile::tempdir().expect("tempdir");
            let (root, outside) = (dir.path().join("etc"), dir.path().join("outside"));
            fs::create_dir_all(root.join("a")).expect("a");
            fs::create_dir_all(outside.join("b")).expect("outside");
            fs::write(outside.join("b/c.conf"), b"outside").expect("outside file");
            fs::write(outside.join("c.conf"), b"outside").expect("outside file");
            match depth {
                0 => symlink(&outside, root.join("a2")).expect("link"),
                1 => symlink(outside.join("b"), root.join("a/b")).expect("link"),
                _ => {
                    fs::create_dir_all(root.join("a/b")).expect("b");
                    symlink(outside.join("c.conf"), root.join("a/b/c.conf")).expect("link");
                }
            }
            let path = match depth {
                0 => "/etc/a2/b/c.conf",
                _ => "/etc/a/b/c.conf",
            };
            let expected = if exists {
                Hash::of(b"outside").as_str().to_owned()
            } else {
                String::new()
            };
            let mut s = service(&root);
            let r = s.write_file(&caller(), path, &expected, b"new");
            assert_eq!(
                r,
                Err(AdminError::Refused(Refusal::IsALink)),
                "depth {depth} exists {exists}"
            );
            for f in ["b/c.conf", "c.conf"] {
                assert_eq!(
                    fs::read(outside.join(f)).expect("read"),
                    b"outside",
                    "{f} was written through a link"
                );
            }
            assert!(leftovers(dir.path()).is_empty());
        }
    }
}

#[test]
fn a_replace_keeps_mode_owner_and_group_and_leaves_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("etc");
    fs::create_dir_all(root.join("sub")).expect("sub");
    let file = root.join("sub/app.conf");
    fs::write(&file, b"old").expect("write");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).expect("chmod");
    let before = fs::metadata(&file).expect("meta");
    let mut s = service(&root);
    let h = s
        .write_file(
            &caller(),
            "/etc/sub/app.conf",
            Hash::of(b"old").as_str(),
            b"new bytes",
        )
        .expect("write");
    assert_eq!(h, Hash::of(b"new bytes").as_str());
    assert_eq!(fs::read(&file).expect("read"), b"new bytes");
    let after = fs::metadata(&file).expect("meta");
    assert_eq!(
        (after.uid(), after.gid(), after.mode() & 0o7777),
        (before.uid(), before.gid(), 0o640)
    );
    assert!(leftovers(dir.path()).is_empty());
    // A stale caller changes nothing.
    assert_eq!(
        s.write_file(
            &caller(),
            "/etc/sub/app.conf",
            Hash::of(b"old").as_str(),
            b"x"
        ),
        Err(AdminError::Changed)
    );
    assert_eq!(fs::read(&file).expect("read"), b"new bytes");
}

#[test]
fn a_created_file_is_root_0644_and_one_folder_may_be_made() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("etc");
    fs::create_dir_all(&root).expect("root");
    let mut s = service(&root);
    let made = s.write_file(&caller(), "/etc/new.d/override.conf", "", b"[Service]\n");
    if is_root() {
        made.expect("create");
        let m = fs::metadata(root.join("new.d/override.conf")).expect("meta");
        assert_eq!((m.uid(), m.gid(), m.mode() & 0o7777), (0, 0, 0o644));
        assert_eq!(
            fs::metadata(root.join("new.d")).expect("folder").mode() & 0o7777,
            0o755
        );
    } else {
        // Not root: the file cannot be given to root, so nothing is left behind.
        assert_eq!(made, Err(AdminError::Failed));
        assert!(!root.join("new.d/override.conf").exists());
    }
    assert!(leftovers(dir.path()).is_empty());
    // Two missing folders are not made.
    assert_eq!(
        s.write_file(&caller(), "/etc/p/q/r.conf", "", b"x"),
        Err(AdminError::Refused(Refusal::BadPath))
    );
    assert!(!root.join("p").exists());
}

#[test]
fn a_folder_a_pipe_and_a_huge_file_are_not_written() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("etc");
    fs::create_dir_all(root.join("folder")).expect("folder");
    rustix::fs::mknodat(
        rustix::fs::CWD,
        root.join("pipe"),
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .expect("mkfifo");
    let big = vec![0u8; MAX_BYTES + 1];
    fs::write(root.join("huge"), &big).expect("huge");
    let mut s = service(&root);
    for p in ["/etc/folder", "/etc/pipe"] {
        assert_eq!(
            s.write_file(&caller(), p, "", b"x"),
            Err(AdminError::Refused(Refusal::NotAFile)),
            "{p}"
        );
    }
    assert_eq!(
        s.write_file(&caller(), "/etc/huge", Hash::of(&big).as_str(), b"x"),
        Err(AdminError::Refused(Refusal::TooLarge))
    );
    assert_eq!(
        fs::read(root.join("huge")).expect("read").len(),
        MAX_BYTES + 1
    );
}

// ---- processes -------------------------------------------------------------------------------

fn start_time(pid: u32) -> u64 {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).expect("stat");
    alder_admin::parse_stat(&stat).expect("parse").start
}

#[test]
fn ad6_a_real_child_is_ended_through_its_handle_and_a_reused_pid_is_not() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut s = service(dir.path());
    let mut child = Command::new("sleep").arg("60").spawn().expect("sleep");
    let (pid, start) = (child.id(), start_time(child.id()));
    // Another start time is another process: nothing is sent.
    assert_eq!(
        s.signal_process(&caller(), pid, start + 1, "kill"),
        Ok(false)
    );
    assert!(
        child.try_wait().expect("wait").is_none(),
        "a reused pid was signalled"
    );
    // The process named is ended.
    assert_eq!(
        s.signal_process(&caller(), pid, start, "terminate"),
        Ok(true)
    );
    let status = child.wait().expect("wait");
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&status),
        Some(15)
    );
    // It is gone now: nothing to send to.
    assert_eq!(s.signal_process(&caller(), pid, start, "kill"), Ok(false));
}

#[test]
fn pid_1_the_helper_and_kernel_threads_are_never_signalled() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut s = service(dir.path());
    let own = std::process::id();
    for pid in [0, 1, own] {
        assert_eq!(
            s.signal_process(&caller(), pid, 1, "kill"),
            Err(AdminError::Refused(Refusal::ProtectedProcess)),
            "pid {pid}"
        );
    }
    // pid 2 is `kthreadd` on a real host; in a container's pid namespace it may not exist.
    if let Ok(text) = fs::read_to_string("/proc/2/stat")
        && alder_admin::parse_stat(&text).is_some_and(|i| i.kernel_thread)
    {
        assert_eq!(
            s.signal_process(&caller(), 2, 2, "kill"),
            Err(AdminError::Refused(Refusal::ProtectedProcess))
        );
    }
    assert!(
        s.authority.asked().is_empty(),
        "somebody was asked about a refused process"
    );
}
