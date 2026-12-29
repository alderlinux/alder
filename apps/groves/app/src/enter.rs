//! `groves enter` and `groves run`: an exec in a grove over Podman's socket.

use crate::service;
use groves_backend::engine::{Exec, Paths};
use groves_core::entry::validate_folder_path;
use rustix::termios::{
    OptionalActions, Termios, Winsize, isatty, tcgetattr, tcgetwinsize, tcsetattr,
};
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The service says the grove is running and which container it is; then Podman's exec side,
/// addressed by that container's full id. Nothing is started here and nothing falls back to the
/// host: a service that cannot be reached, a grove that is not there or was replaced, or a start
/// that did not end in a running container ends the command with its reason.
fn ready(name: &str, expect: Option<&str>) -> Result<(Exec, service::Ready), ExitCode> {
    let Some(paths) = Paths::from_env() else {
        eprintln!("groves: HOME is not set");
        return Err(ExitCode::from(service::status::USAGE));
    };
    let target = service::start(name, expect).map_err(service::Stop::report)?;
    let exec = Exec::connect(&paths, None).map_err(|e| {
        eprintln!("groves: {e}");
        ExitCode::from(service::status::FAILED)
    })?;
    Ok((exec, target))
}

fn size() -> (u16, u16) {
    let w: Winsize = tcgetwinsize(std::io::stdin().as_fd()).unwrap_or(Winsize {
        ws_row: 24,
        ws_col: 80,
        ws_xpixel: 0,
        ws_ypixel: 0,
    });
    (w.ws_col.max(1), w.ws_row.max(1))
}

/// Puts the terminal in raw mode and puts it back, whatever happens.
struct Raw(Termios);

impl Raw {
    fn on() -> Option<Self> {
        let stdin = std::io::stdin();
        if !isatty(stdin.as_fd()) {
            return None;
        }
        let saved = tcgetattr(stdin.as_fd()).ok()?;
        let mut raw = saved.clone();
        raw.make_raw();
        tcsetattr(stdin.as_fd(), OptionalActions::Flush, &raw).ok()?;
        Some(Self(saved))
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "restoring a terminal that is gone is fine"
        )]
        let _ = tcsetattr(std::io::stdin().as_fd(), OptionalActions::Flush, &self.0);
    }
}

/// A shell in the grove, with this terminal wired through.
pub fn enter(name: &str, expect: Option<&str>, folder: Option<&str>) -> ExitCode {
    // Reject syntactically invalid explicit folders before touching the bus or starting anything.
    if let Some(raw) = folder
        && let Err(e) = validate_folder_path(Path::new(raw))
    {
        eprintln!("groves: refusing invalid folder: {e}");
        return ExitCode::from(service::status::REFUSED);
    }
    let (engine, target) = match ready(name, expect) {
        Ok(r) => r,
        Err(code) => return code,
    };
    let resolved =
        match engine.resolve_spec(&target.pin, &target.grove, folder.map(Path::new), None) {
            Ok(r) => r,
            Err(refusal) => {
                eprintln!("groves: {refusal}");
                return ExitCode::from(service::status::REFUSED);
            }
        };
    if let Some(notice) = &resolved.notice {
        eprintln!("{notice}");
    }
    let (cols, rows) = size();
    let session = match engine
        .client
        .exec_tty(&target.pin.container, &resolved.spec, cols, rows)
    {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("groves: could not enter {name}: {e}");
            return ExitCode::from(1);
        }
    };
    let raw = Raw::on();
    let done = Arc::new(AtomicBool::new(false));
    // Keystrokes in. This thread may stay blocked in read() when the shell
    // exits first; the process ends right after, so it is tracked until exit.
    if let Ok(mut out) = session.writer() {
        groves_backend::service::jobs::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut stdin = std::io::stdin().lock();
            while let Ok(n) = stdin.read(&mut buf) {
                let Some(chunk) = buf.get(..n).filter(|c| !c.is_empty()) else {
                    break;
                };
                if out.write_all(chunk).is_err() {
                    break;
                }
            }
        });
    }
    // Window size: poll, which needs no signal handler.
    let resize_handle = {
        let session = Arc::clone(&session);
        let done = Arc::clone(&done);
        std::thread::spawn(move || {
            let mut last = (cols, rows);
            while !done.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(200));
                let now = size();
                if now != last {
                    last = now;
                    #[expect(
                        clippy::let_underscore_must_use,
                        reason = "a resize that fails means the session ended"
                    )]
                    let _ = session.resize(now.0, now.1);
                }
            }
        })
    };
    // Output out.
    if let Ok(mut input) = session.reader() {
        let mut stdout = std::io::stdout().lock();
        let mut buf = [0u8; 16 * 1024];
        while let Ok(n) = input.read(&mut buf) {
            let Some(chunk) = buf.get(..n).filter(|c| !c.is_empty()) else {
                break;
            };
            if stdout
                .write_all(chunk)
                .and_then(|()| stdout.flush())
                .is_err()
            {
                break;
            }
        }
    }
    done.store(true, Ordering::Relaxed);
    if let Err(_panic) = resize_handle.join() {
        tracing::warn!("groves enter resize monitor thread panicked");
    }
    drop(raw);
    // A status that cannot be read is a failure, never a zero.
    match session.exit_code() {
        Ok(code) => code_of(code),
        Err(e) => {
            eprintln!("groves: could not read the shell's exit status: {e}");
            ExitCode::from(service::status::FAILED)
        }
    }
}

/// A command in the grove: its output here, its exit code as ours.
pub fn run(name: &str, expect: Option<&str>, command: &[String]) -> ExitCode {
    let (engine, target) = match ready(name, expect) {
        Ok(r) => r,
        Err(code) => return code,
    };
    let container = &target.pin.container;
    let spec = engine.spec(container, Some(command.to_vec()));
    let result = engine.client.exec(container, &spec, |is_out, bytes| {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "stdout or stderr closed: nothing to report to"
        )]
        let _ = if is_out {
            let mut o = std::io::stdout().lock();
            o.write_all(bytes).and_then(|()| o.flush())
        } else {
            let mut e = std::io::stderr().lock();
            e.write_all(bytes).and_then(|()| e.flush())
        };
    });
    match result {
        Ok(out) => code_of(out.exit_code),
        Err(e) => {
            eprintln!("groves: {e}");
            ExitCode::from(1)
        }
    }
}

fn code_of(code: i64) -> ExitCode {
    ExitCode::from(u8::try_from(code.clamp(0, 255)).unwrap_or(1))
}
