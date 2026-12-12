//! The warn-once rule. Alone in its binary: tracing caches whether a callsite is enabled, so a
//! scoped subscriber is only reliable when no other test in the process logs.

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use alder_proc::machine::{Machine, Pressure};
use alder_procfs::MachineFs;

struct Count(Arc<AtomicUsize>);
impl tracing::Subscriber for Count {
    fn enabled(&self, m: &tracing::Metadata<'_>) -> bool {
        *m.level() == tracing::Level::WARN
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, _: &tracing::Event<'_>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

#[test]
fn a_failing_source_warns_once_until_it_recovers() {
    let dir = tree();
    let count = Arc::new(AtomicUsize::new(0));
    let broken = dir.path().join("proc/pressure/memory");
    tracing::subscriber::with_default(Count(count.clone()), || {
        let mut m = MachineFs::new(dir.path().join("proc"), dir.path().join("sys"));
        fs::write(&broken, "nonsense\n").unwrap();
        for _ in 0..3 {
            assert!(m.read().unwrap().memory.pressure.is_none());
        }
        assert_eq!(
            count.load(Ordering::SeqCst),
            1,
            "three failures, one warning"
        );
        fs::write(&broken, "some avg10=0.00 avg60=0 avg300=0 total=1\n").unwrap();
        assert_eq!(m.read().unwrap().memory.pressure, Some(Pressure::None));
        fs::write(&broken, "nonsense\n").unwrap();
        m.read().unwrap();
        assert_eq!(
            count.load(Ordering::SeqCst),
            2,
            "failed again after succeeding"
        );
    });
}

fn tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("proc/pressure")).unwrap();
    fs::create_dir_all(dir.path().join("sys")).unwrap();
    fs::write(dir.path().join("proc/stat"), "cpu 1 0 1 1 0 0 0 0\n").unwrap();
    fs::write(
        dir.path().join("proc/meminfo"),
        "MemTotal: 2 kB\nMemAvailable: 1 kB\nCached: 1 kB\n",
    )
    .unwrap();
    dir
}
