use super::*;
use std::io;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl io::Write for Capture {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Ok(mut v) = self.0.lock() {
            v.extend_from_slice(buf);
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Capture {
    type Writer = Capture;
    fn make_writer(&'a self) -> Capture {
        self.clone()
    }
}

/// What a subscriber with the filter for `directives` writes for one line at each level.
fn lines(directives: Option<&str>) -> String {
    let out = Capture::default();
    let layer = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .without_time()
        .with_writer(out.clone())
        .with_filter(filter(directives).filter);
    tracing::subscriber::with_default(Registry::default().with(layer), || {
        tracing::error!("e-line");
        tracing::info!(count = 3, "i-line");
        tracing::debug!("d-line");
    });
    let bytes = out.0.lock().map(|v| v.clone()).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn the_default_filter_is_info() {
    let got = lines(None);
    assert!(got.contains("e-line") && got.contains("i-line"), "{got}");
    assert!(!got.contains("d-line"), "{got}");
    assert!(got.contains("count=3"), "fields are kept: {got}");
    assert_eq!(lines(Some("  ")), got);
}

#[test]
fn a_directive_changes_the_level() {
    assert!(lines(Some("debug")).contains("d-line"));
    let warn = lines(Some("warn"));
    assert!(
        warn.contains("e-line") && !warn.contains("i-line"),
        "{warn}"
    );
}

#[test]
fn a_bad_directive_falls_back_and_says_why() {
    let f = filter(Some("info,=[nonsense"));
    assert!(
        f.rejected
            .is_some_and(|r| r.contains("ALDER_LOG=info,=[nonsense"))
    );
    assert!(!lines(Some("info,=[nonsense")).contains("d-line"));
    assert!(filter(Some("warn,alder_notifyd=debug")).rejected.is_none());
    assert!(filter(None).rejected.is_none());
}

#[test]
fn init_installs_one_logger_and_only_one() {
    let id = AppId::new("dev.alderlinux.Test");
    // Which sink depends on the machine: a journal socket here, standard error in a container.
    assert!(matches!(init(&id), Ok(Sink::Journal | Sink::Stderr)));
    assert_eq!(init(&id), Err(InitError::AlreadyInitialised));
}
