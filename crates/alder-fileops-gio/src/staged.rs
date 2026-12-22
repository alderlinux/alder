//! Finding and removing the staged copies of writers that are gone (#1227).
//!
//! The naming and the decision are pure and live in [`alder_fileops::StageId`]; this module
//! reads `/proc` and the file's owner and removes what that decision allows, and nothing else.

use alder_fileops::{Probe, StageId, Verdict};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// The identity of this process: boot, PID namespace, pid and start time. `None` where `/proc`
/// does not give them (the copy then stages under a name that is never swept).
pub(crate) fn me() -> Option<StageId> {
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    let hex: String = boot
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(16)
        .collect();
    let pid = std::process::id();
    let Some(Probe::Running { start }) = probe(pid) else {
        return None;
    };
    Some(StageId {
        boot: u64::from_str_radix(&hex, 16).ok()?,
        pid_ns: pid_ns()?,
        pid,
        start,
    })
}

fn pid_ns() -> Option<u64> {
    std::fs::metadata("/proc/self/ns/pid").ok().map(|m| m.ino())
}

/// What `/proc/<pid>/stat` says; `None` when it cannot be told (never taken for "gone").
pub(crate) fn probe(pid: u32) -> Option<Probe> {
    let stat = match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Probe::Gone),
        Err(_) => return None,
    };
    // `pid (comm) state ...`: comm may hold spaces and parentheses, so cut at the last `)`.
    let (_, rest) = stat.rsplit_once(')')?;
    let mut fields = rest.split_whitespace();
    if matches!(fields.next()?, "Z" | "X") {
        return Some(Probe::Zombie);
    }
    // Field 22 overall; `state` (field 3) is already taken.
    let start = fields.nth(18)?.parse().ok()?;
    Some(Probe::Running { start })
}

/// Removes, from `dir`, the staged copies whose writer is provably dead and that belong to
/// `uid`; returns how many. A name that is not exactly a staged name, a writer that is running
/// or cannot be told, a file of another owner and anything that is not a plain file or a link
/// stay.
pub(crate) fn sweep(dir: &Path, here: &StageId, uid: u32) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(writer) = name.to_str().and_then(StageId::parse) else {
            continue;
        };
        let Some(seen) = probe(writer.pid) else {
            continue;
        };
        if writer.judge(here, seen) != Verdict::Dead {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() || meta.uid() != uid {
            continue;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => removed = removed.saturating_add(1),
            Err(e) => tracing::debug!(?path, %e, "a dead copy's staged file was not removed"),
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GioFs;
    use alder_fileops::{Path as FsPath, Tree};
    use std::fs;
    use std::process::{Child, Command, Stdio};

    fn sleeper() -> Child {
        Command::new("sleep")
            .arg("60")
            .stdout(Stdio::null())
            .spawn()
            .expect("sleep starts")
    }

    /// The staged name `child` would have written.
    fn name_of(child: &Child, target: &str, attempt: u32) -> String {
        let Some(Probe::Running { start }) = probe(child.id()) else {
            panic!("the child runs");
        };
        StageId {
            pid: child.id(),
            start,
            ..me().expect("an identity")
        }
        .name(target, attempt)
    }

    fn path(p: &std::path::Path) -> FsPath {
        FsPath::parse(p.to_str().expect("utf-8")).expect("absolute")
    }

    #[test]
    fn a_copy_removes_what_a_killed_writer_left_and_nothing_a_user_made() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let dest = dir.path().join("dest");
        fs::create_dir(&dest).expect("dest");
        fs::write(dir.path().join("src.bin"), b"payload").expect("source");

        // A writer that is killed with -9 and reaped, and one that keeps running.
        let mut dead = sleeper();
        let leftover = dest.join(name_of(&dead, "f1.bin", 0));
        let mut live = sleeper();
        let running = dest.join(name_of(&live, "f2.bin", 0));
        for p in [&leftover, &running] {
            fs::write(p, vec![7u8; 4096]).expect("a staged file");
        }
        dead.kill().expect("kill -9");
        dead.wait().expect("reaped");

        // Negative controls: files a user made, with similar names.
        let mut same_shape = StageId::parse(&name_of(&live, "x", 0)).expect("parses");
        same_shape.boot ^= 1; // another boot: unprovable
        let others = [
            dest.join(".notes.alder-copy-0"),
            dest.join("notes.alder-copy-final.txt"),
            dest.join(format!(
                "{}.bak",
                leftover.file_name().unwrap().to_str().unwrap()
            )),
            dest.join(same_shape.name("other-boot", 0)),
            dest.join(
                StageId {
                    pid_ns: 1,
                    ..same_shape
                }
                .name("other-ns", 0),
            ),
        ];
        for p in &others {
            fs::write(p, b"mine").expect("a user's file");
        }
        // A folder with a staged name is not a file of a copy either.
        let dead_folder = {
            let mut c = sleeper();
            let n = dest.join(name_of(&c, "folder", 0));
            c.kill().expect("kill");
            c.wait().expect("reaped");
            n
        };
        fs::create_dir(&dead_folder).expect("a folder");

        let mut gio = GioFs::new();
        gio.copy(
            &path(&dir.path().join("src.bin")),
            &path(&dest.join("out.bin")),
            false,
            &mut |_| true,
        )
        .expect("the copy");

        assert!(!leftover.exists(), "the dead writer's file is removed");
        assert!(running.exists(), "a running writer's file stays");
        for p in &others {
            assert_eq!(fs::read(p).expect("still there"), b"mine", "{p:?}");
        }
        assert!(dead_folder.is_dir(), "a folder is never removed");
        assert_eq!(fs::read(dest.join("out.bin")).expect("copied"), b"payload");
        let staged_by_us: Vec<_> = fs::read_dir(&dest)
            .expect("list")
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("alder-copy-"))
            .map(|e| e.file_name())
            .collect();
        assert!(
            !staged_by_us
                .iter()
                .any(|n| n.to_string_lossy().contains("out.bin")),
            "the copy's own stage is renamed away: {staged_by_us:?}"
        );
        live.kill().expect("stop the live writer");
        live.wait().expect("reaped");
    }

    #[test]
    fn a_reused_pid_and_a_zombie_are_told_from_a_live_writer() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let here = me().expect("an identity");
        let uid = crate::details::my_uid();

        // The pid is alive but is not the process that staged (a different start time).
        let mut live = sleeper();
        let reused = StageId {
            pid: live.id(),
            start: 1,
            ..here
        };
        fs::write(dir.path().join(reused.name("a", 0)), b"x").expect("write");
        // A zombie: killed and not yet waited for.
        let mut zombie = sleeper();
        let z = dir.path().join(name_of(&zombie, "b", 0));
        fs::write(&z, b"x").expect("write");
        zombie.kill().expect("kill");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while probe(zombie.id()) != Some(Probe::Zombie) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(probe(zombie.id()), Some(Probe::Zombie));
        assert_eq!(sweep(dir.path(), &here, uid), 2);
        assert!(!z.exists());
        // Not the owner: nothing is removed.
        let mut gone = sleeper();
        let n = dir.path().join(name_of(&gone, "c", 0));
        fs::write(&n, b"x").expect("write");
        gone.kill().expect("kill");
        gone.wait().expect("reaped");
        assert_eq!(sweep(dir.path(), &here, uid.wrapping_add(1)), 0);
        assert!(n.exists());
        zombie.wait().expect("reaped");
        live.kill().expect("stop the live writer");
        live.wait().expect("reaped");
    }
}
