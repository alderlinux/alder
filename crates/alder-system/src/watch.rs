//! Following the sound server, so that what shows the volume changes when the volume does, whoever
//! changed it: the volume keys, another app, the output plugged in or chosen (#1475). The server
//! speaks (`pactl subscribe`); nothing here asks again on a timer, so a quiet machine stays asleep
//! (#1459).

use std::cell::{Cell, RefCell};
use std::ffi::OsStr;
use std::rc::Rc;
use std::time::Duration;

use gio::prelude::*;

/// Events come in bursts (a slider being dragged, a card arriving): read once after each.
const BURST: Duration = Duration::from_millis(40);
/// The longest wait before trying the sound server again, when it will not be followed.
const LONGEST_WAIT: u32 = 60;

/// Whether a line of `pactl subscribe` can change what the volume reads: an output (its level,
/// mute or port) or the server itself (which output is the default). Streams and clients come and
/// go without that, and every `wpctl` call is a client.
pub fn is_output_event(line: &str) -> bool {
    line.split_once(" on ")
        .and_then(|(_, what)| what.split_whitespace().next())
        .is_some_and(|kind| kind == "sink" || kind == "server")
}

/// Following stops when this is dropped.
pub struct VolumeWatch {
    stopped: Rc<Cell<bool>>,
    child: Rc<RefCell<Option<gio::Subprocess>>>,
}

impl Drop for VolumeWatch {
    fn drop(&mut self) {
        self.stopped.set(true);
        if let Some(child) = self.child.take() {
            child.force_exit();
        }
    }
}

/// Calls `changed` on the thread-default GLib main context after the default output's volume or
/// mute, or the default output itself, may have changed. The callback reads what it shows.
#[must_use = "following stops when the watch is dropped"]
pub fn watch_volume(changed: impl Fn() + 'static) -> VolumeWatch {
    follow(&["pactl", "subscribe"], changed)
}

fn follow(command: &'static [&'static str], changed: impl Fn() + 'static) -> VolumeWatch {
    let stopped: Rc<Cell<bool>> = Rc::default();
    let child: Rc<RefCell<Option<gio::Subprocess>>> = Rc::default();
    let watch = VolumeWatch {
        stopped: stopped.clone(),
        child: child.clone(),
    };
    let changed = Rc::new(changed);
    let due: Rc<Cell<bool>> = Rc::default();
    let tell = {
        let stopped = stopped.clone();
        move || {
            if due.replace(true) {
                return;
            }
            let (due, stopped, changed) = (due.clone(), stopped.clone(), changed.clone());
            // On the thread-default context, like the reader (a plain timeout would not be).
            glib::spawn_future_local(async move {
                glib::timeout_future(BURST).await;
                due.set(false);
                if !stopped.get() {
                    changed();
                }
            });
        }
    };
    glib::spawn_future_local(async move {
        let mut wait = 1_u32;
        let mut again = false;
        while !stopped.get() {
            let launcher = gio::SubprocessLauncher::new(
                gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE,
            );
            // Its lines are translated otherwise.
            launcher.setenv("LC_ALL", "C", true);
            let spawned = launcher.spawn(&command.iter().map(OsStr::new).collect::<Vec<_>>());
            let started = match spawned {
                Ok(started) => started,
                Err(e) => {
                    tracing::warn!("cannot follow the volume: {e}");
                    return;
                }
            };
            let Some(pipe) = started.stdout_pipe() else {
                return;
            };
            child.replace(Some(started));
            // What changed while the server was not being followed.
            if again {
                tell();
            }
            let lines = gio::DataInputStream::new(&pipe);
            while let Ok(Some(line)) = lines.read_line_utf8_future(glib::Priority::DEFAULT).await {
                wait = 1;
                if is_output_event(&line) {
                    tell();
                }
            }
            if stopped.get() {
                return;
            }
            // The sound server restarted, or is not there yet.
            glib::timeout_future_seconds(wait).await;
            wait = wait.saturating_mul(2).min(LONGEST_WAIT);
            again = true;
        }
    });
    watch
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_outputs_and_the_server_move_the_volume() {
        for yes in [
            "Event 'change' on sink #51",
            "Event 'new' on sink #68",
            "Event 'remove' on sink #68",
            "Event 'change' on server #0",
        ] {
            assert!(is_output_event(yes), "{yes}");
        }
        for no in [
            "Event 'change' on sink-input #3",
            "Event 'new' on client #90",
            "Event 'change' on source #2",
            "Event 'change' on card #40",
            "",
            "Connection terminated",
        ] {
            assert!(!is_output_event(no), "{no}");
        }
    }

    /// Runs a fresh main context for `time`.
    fn run_for(context: &glib::MainContext, time: Duration) {
        let end = std::time::Instant::now() + time;
        while std::time::Instant::now() < end {
            context.iteration(false);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_burst_is_told_once_and_nothing_is_told_after_the_watch_is_dropped() {
        const SERVER: &[&str] = &[
            "sh",
            "-c",
            "echo \"Event 'change' on sink #1\"; echo \"Event 'change' on sink #1\"; \
             echo \"Event 'new' on client #2\"; sleep 0.6; echo \"Event 'change' on server #0\"; sleep 30",
        ];
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| {
                let told: Rc<Cell<u32>> = Rc::default();
                let count = told.clone();
                let watch = follow(SERVER, move || count.set(count.get() + 1));
                run_for(&context, Duration::from_millis(400));
                assert_eq!(told.get(), 1, "the burst");
                run_for(&context, Duration::from_millis(600));
                assert_eq!(told.get(), 2, "the later change");
                drop(watch);
                run_for(&context, Duration::from_millis(300));
                assert_eq!(told.get(), 2);
            })
            .unwrap();
    }
}
