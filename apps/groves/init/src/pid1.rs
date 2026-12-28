//! Phase 5: PID 1 signal-handling and host-sync event loop.
//!
//! Uses `signalfd` (`SIGTERM`, `SIGINT`, `SIGCHLD`), `inotify` on `/run/host/etc`,
//! and `rustix::event::poll` with a 15-second fallback so:
//! - `SIGTERM` and `SIGINT` terminate cleanly with exit status 0 immediately (GI3).
//! - Exited child processes are reaped promptly via `wait(WaitOptions::NOHANG)` (GI3).
//! - Host `/etc/{hostname,hosts,localtime,resolv.conf}` changes are synced in-place.

use crate::emit_warn;
use crate::mounts::{bind_mount_ro, read_mountinfo, resolve_host_path};
use crate::user::atomic_write;
use groves_core::init::{HOST_SYNC_FILES, is_mountpoint};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fd::{AsFd, FromRawFd, OwnedFd};
use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
use rustix::io::{Errno, read};
use rustix::mount::{UnmountFlags, unmount};
use rustix::process::{WaitOptions, wait};
use rustix::system::sethostname;
use std::fs;
use std::io;
use std::mem::{MaybeUninit, offset_of, size_of};
use std::path::Path;
use std::process::ExitCode;

const POLL_FALLBACK_SECS: i64 = 15;
const SIGNALFD_SIGINFO_SIZE: usize = size_of::<libc::signalfd_siginfo>();
const _: () = assert!(offset_of!(libc::signalfd_siginfo, ssi_signo) == 0);

fn create_signalfd() -> io::Result<OwnedFd> {
    // SAFETY: `sigemptyset`, `sigaddset`, `sigprocmask`, and `signalfd` operate
    // strictly on stack-local `sigset_t` and return either a valid new fd or -1.
    unsafe {
        let mut mask: libc::sigset_t = std::mem::zeroed();
        if libc::sigemptyset(&raw mut mask) != 0 {
            return Err(io::Error::last_os_error());
        }
        for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGCHLD] {
            if libc::sigaddset(&raw mut mask, sig) != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        if libc::sigprocmask(libc::SIG_BLOCK, &raw const mask, std::ptr::null_mut()) != 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = libc::signalfd(-1, &raw const mask, libc::SFD_NONBLOCK | libc::SFD_CLOEXEC);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(OwnedFd::from_raw_fd(fd))
    }
}

fn create_host_etc_watch() -> Option<OwnedFd> {
    let ifd = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC).ok()?;
    let flags =
        WatchFlags::CLOSE_WRITE | WatchFlags::MOVED_TO | WatchFlags::CREATE | WatchFlags::ATTRIB;
    inotify::add_watch(&ifd, "/run/host/etc", flags).ok()?;
    Some(ifd)
}

fn reap_children() {
    loop {
        match wait(WaitOptions::NOHANG) {
            Ok(Some(_)) => {}
            Ok(None) | Err(Errno::CHILD) => break,
            Err(_) => break,
        }
    }
}

fn drain_signals(sfd: &OwnedFd) -> bool {
    let mut should_exit = false;
    let mut buf = [0u8; SIGNALFD_SIGINFO_SIZE];
    loop {
        match read(sfd, &mut buf) {
            Ok(n) if n >= 4 => {
                let signo = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as i32;
                if signo == libc::SIGTERM || signo == libc::SIGINT {
                    should_exit = true;
                } else if signo == libc::SIGCHLD {
                    reap_children();
                }
            }
            Ok(_) | Err(Errno::AGAIN | Errno::INTR) => break,
            Err(_) => break,
        }
    }
    should_exit
}

fn drain_inotify(ifd: &OwnedFd) {
    let mut buf = [MaybeUninit::uninit(); 1024];
    let mut reader = inotify::Reader::new(ifd.as_fd(), &mut buf);
    loop {
        match reader.next() {
            Ok(_) => {}
            Err(Errno::AGAIN | Errno::INTR) => break,
            Err(_) => break,
        }
    }
}

fn sync_host_files() {
    let entries = read_mountinfo();
    for path in HOST_SYNC_FILES {
        let host_path = format!("/run/host{path}");
        let src = resolve_host_path(&host_path);
        let Ok(host_bytes) = fs::read(&src) else {
            continue;
        };
        let dst = Path::new(path);
        let guest_bytes = fs::read(dst).ok();
        if guest_bytes.as_deref() == Some(host_bytes.as_slice()) {
            continue;
        }

        if is_mountpoint(&entries, path) {
            let _ = unmount(dst, UnmountFlags::DETACH);
            let fresh_entries = read_mountinfo();
            if bind_mount_ro(&src, dst, &fresh_entries).is_err() {
                let _ = atomic_write(dst, &host_bytes, 0o644);
            }
        } else {
            let _ = atomic_write(dst, &host_bytes, 0o644);
        }

        if path == "/etc/hostname"
            && let Ok(text) = std::str::from_utf8(&host_bytes)
        {
            let name = text.trim();
            if !name.is_empty() {
                let _ = sethostname(name.as_bytes());
            }
        }
    }
}

/// Run the PID 1 event loop until `SIGTERM` or `SIGINT` arrives.
pub(crate) fn run_event_loop() -> ExitCode {
    let sfd = match create_signalfd() {
        Ok(fd) => fd,
        Err(err) => {
            emit_warn(&format!("signalfd setup failed ({err}); exiting"));
            return ExitCode::from(1);
        }
    };
    let inotify_fd = create_host_etc_watch();
    let timeout = Timespec {
        tv_sec: POLL_FALLBACK_SECS,
        tv_nsec: 0,
    };

    loop {
        let mut fds = Vec::with_capacity(2);
        fds.push(PollFd::new(&sfd, PollFlags::IN));
        if let Some(ref ifd) = inotify_fd {
            fds.push(PollFd::new(ifd, PollFlags::IN));
        }

        match poll(&mut fds, Some(&timeout)) {
            Ok(0) => {
                reap_children();
                sync_host_files();
            }
            Ok(_) => {
                if fds
                    .first()
                    .is_some_and(|p| p.revents().contains(PollFlags::IN))
                    && drain_signals(&sfd)
                {
                    reap_children();
                    return ExitCode::SUCCESS;
                }
                if fds
                    .get(1)
                    .is_some_and(|p| p.revents().contains(PollFlags::IN))
                    && let Some(ref ifd) = inotify_fd
                {
                    drain_inotify(ifd);
                    sync_host_files();
                }
            }
            Err(Errno::INTR) => {
                reap_children();
            }
            Err(_) => {
                reap_children();
            }
        }
    }
}
