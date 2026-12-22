use alder_admin::{Event, Journal};

/// Every call, to the journal through `tracing`: who, what, both hashes. Never the bytes.
#[derive(Debug, Default)]
pub struct TracingJournal;

impl Journal for TracingJournal {
    fn record(&mut self, event: Event) {
        match event {
            Event::Write {
                caller,
                path,
                before,
                after,
                outcome,
            } => tracing::info!(
                uid = ?caller.uid,
                pid = ?caller.pid,
                peer = %caller.bus_name,
                path = %path,
                before = before.as_ref().map_or("-", |h| h.as_str()),
                after = after.as_ref().map_or("-", |h| h.as_str()),
                outcome = %outcome,
                "WriteFile"
            ),
            Event::Signal {
                caller,
                pid,
                start_time,
                signal,
                outcome,
            } => tracing::info!(
                uid = ?caller.uid,
                pid = ?caller.pid,
                peer = %caller.bus_name,
                target = pid,
                start_time,
                signal = %signal,
                outcome = %outcome,
                "SignalProcess"
            ),
        }
    }
}
