//! The name of a staged copy, and the rule for when one may be swept (#1227).
//!
//! [`Tree::copy`](crate::Tree::copy) writes to a hidden sibling of its destination and renames it
//! into place. A writer killed in between (`kill -9`, a crash, a power cut) leaves that sibling
//! behind. The staged name therefore carries the writer's identity, so a later run can prove the
//! writer is gone, and nothing else:
//!
//! ```text
//! .<target>.alder-copy-<boot>-<pidns>-<pid>-<start>-<n>
//! ```
//!
//! `boot` is the first 64 bits of the kernel's boot id, `pidns` the inode of the writer's PID
//! namespace, `pid` its process id, `start` its start time in clock ticks since boot (so a reused
//! pid is told from the writer), and `n` the attempt; all hexadecimal but `n`. [`StageId::judge`]
//! is the whole decision, pure: a staged file is [`Verdict::Dead`] only when it was written on
//! this boot in this PID namespace and the process is gone (or a zombie, or a different process
//! that has the pid now). A name from another boot, another namespace or another machine, a name
//! of an older format, and anything that does not parse is [`Verdict::Unknown`]: it may be a
//! user's file or a live writer elsewhere, and is never removed. The edge (`alder-fileops-gio`)
//! reads `/proc`, checks the file is a plain file or link owned by the person, and removes it.

/// The text between the target's name and the writer's identity.
const MARK: &str = ".alder-copy-";

/// The longest part of the target's name kept in a staged name (a file name is at most 255
/// bytes; the name is cosmetic, the identity is what counts).
const TARGET_KEPT: usize = 100;

/// What an edge reads about a process from the system.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Probe {
    /// No such process.
    Gone,
    /// A process with this pid exists, started at `start` (clock ticks since boot).
    Running { start: u64 },
    /// The process has exited and is waiting to be reaped.
    Zombie,
}

/// The answer of [`StageId::judge`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verdict {
    /// The writer is provably gone: the staged file is a leftover.
    Dead,
    /// The writer may be running.
    Live,
    /// It cannot be told (another boot, namespace or machine): leave the file alone.
    Unknown,
}

/// A writer's identity, as written into a staged name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StageId {
    pub boot: u64,
    pub pid_ns: u64,
    pub pid: u32,
    pub start: u64,
}

impl StageId {
    /// The staged name for `target` (a file name), attempt `attempt`.
    pub fn name(&self, target: &str, attempt: u32) -> String {
        let kept: String = target.chars().take(TARGET_KEPT).collect();
        format!(
            ".{kept}{MARK}{:016x}-{:x}-{:x}-{:x}-{attempt}",
            self.boot, self.pid_ns, self.pid, self.start
        )
    }

    /// The identity in a staged name, or `None` if `file_name` is not exactly a name [`name`]
    /// makes (a user's `.x.alder-copy-1`, or one with extra text, is not).
    ///
    /// [`name`]: StageId::name
    pub fn parse(file_name: &str) -> Option<StageId> {
        let body = file_name.strip_prefix('.')?;
        let (target, tail) = body.rsplit_once(MARK)?;
        if target.is_empty() {
            return None;
        }
        let mut parts = tail.split('-');
        let boot = parts.next()?;
        let pid_ns = parts.next()?;
        let pid = parts.next()?;
        let start = parts.next()?;
        let attempt = parts.next()?;
        if parts.next().is_some() || boot.len() != 16 {
            return None;
        }
        let id = StageId {
            boot: u64::from_str_radix(boot, 16).ok()?,
            pid_ns: u64::from_str_radix(pid_ns, 16).ok()?,
            pid: u32::from_str_radix(pid, 16).ok()?,
            start: u64::from_str_radix(start, 16).ok()?,
        };
        let attempt: u32 = attempt.parse().ok()?;
        // Only the canonical spelling: the name must be what `name` writes for it.
        (id.name(target, attempt) == file_name).then_some(id)
    }

    /// Whether the writer named by `self` is gone, given who is asking (`here`: this boot and
    /// this PID namespace; the other fields are ignored) and what the system says about the pid
    /// (`probe`, read only when the boot and namespace match).
    pub fn judge(&self, here: &StageId, probe: Probe) -> Verdict {
        if self.boot != here.boot || self.pid_ns != here.pid_ns || self.pid == 0 {
            return Verdict::Unknown;
        }
        match probe {
            Probe::Gone | Probe::Zombie => Verdict::Dead,
            Probe::Running { start } if start == self.start => Verdict::Live,
            Probe::Running { .. } => Verdict::Dead,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: StageId = StageId {
        boot: 0xabcd,
        pid_ns: 4_026_531_836,
        pid: 100,
        start: 5000,
    };

    #[test]
    fn a_name_round_trips() {
        for target in ["f1.bin", "a b", "x.alder-copy-y", "ünï.txt"] {
            let name = ME.name(target, 3);
            assert_eq!(StageId::parse(&name), Some(ME), "{name}");
        }
    }

    #[test]
    fn a_long_target_keeps_the_name_short() {
        let name = ME.name(&"x".repeat(250), 0);
        assert!(name.len() < 200, "{}", name.len());
        assert_eq!(StageId::parse(&name), Some(ME));
    }

    #[test]
    fn what_is_not_exactly_a_staged_name_does_not_parse() {
        let good = ME.name("f", 0);
        for bad in [
            ".f.alder-copy-0".to_owned(),
            "f.alder-copy-0".to_owned(),
            "my.alder-copy-notes.txt".to_owned(),
            format!("{good}x"),
            format!("{good}-1"),
            format!("x{good}"),
            good.replace("000000000000abcd", "abcd"),
            good.to_uppercase(),
            good.replace("-0", "-00"),
            good.replace("-0", "-+0"),
            ".alder-copy-0000000000000abcd-1-2-3-0".to_owned(),
            String::new(),
        ] {
            assert_eq!(StageId::parse(&bad), None, "{bad}");
        }
    }

    #[test]
    fn only_a_gone_writer_of_this_boot_and_namespace_is_dead() {
        let writer = StageId { pid: 7, ..ME };
        let ask = |w: &StageId, p| w.judge(&ME, p);
        assert_eq!(ask(&writer, Probe::Gone), Verdict::Dead);
        assert_eq!(ask(&writer, Probe::Zombie), Verdict::Dead);
        assert_eq!(ask(&writer, Probe::Running { start: 5000 }), Verdict::Live);
        assert_eq!(
            ask(&writer, Probe::Running { start: 6000 }),
            Verdict::Dead,
            "the pid was reused"
        );
        let other_boot = StageId { boot: 1, ..writer };
        let other_ns = StageId {
            pid_ns: 1,
            ..writer
        };
        let no_pid = StageId { pid: 0, ..writer };
        for w in [other_boot, other_ns, no_pid] {
            assert_eq!(ask(&w, Probe::Gone), Verdict::Unknown);
        }
    }
}

#[expect(unexpected_cfgs, reason = "Kani bounded verification harness")]
mod kani_proofs {
    #[cfg(kani)]
    use super::*;

    /// Dead-writer sweep safety: `StageId::judge` NEVER classifies a writer from another boot,
    /// another PID namespace, pid 0, or a currently-running process with matching start time as
    /// `Verdict::Dead`.
    #[cfg(kani)]
    #[kani::proof]
    fn staged_judge_never_marks_foreign_or_live_writer_dead() {
        let writer = StageId {
            boot: kani::any(),
            pid_ns: kani::any(),
            pid: kani::any(),
            start: kani::any(),
        };
        let here = StageId {
            boot: kani::any(),
            pid_ns: kani::any(),
            pid: kani::any(),
            start: kani::any(),
        };
        let probe_tag: u8 = kani::any();
        kani::assume(probe_tag < 3);
        let probe_start: u64 = kani::any();
        let probe = match probe_tag {
            0 => Probe::Gone,
            1 => Probe::Zombie,
            _ => Probe::Running { start: probe_start },
        };

        let verdict = writer.judge(&here, probe);
        if writer.boot != here.boot || writer.pid_ns != here.pid_ns || writer.pid == 0 {
            assert_eq!(verdict, Verdict::Unknown);
        } else {
            match probe {
                Probe::Gone | Probe::Zombie => assert_eq!(verdict, Verdict::Dead),
                Probe::Running { start } if start == writer.start => {
                    assert_eq!(verdict, Verdict::Live);
                }
                Probe::Running { .. } => assert_eq!(verdict, Verdict::Dead),
            }
        }
    }
}
